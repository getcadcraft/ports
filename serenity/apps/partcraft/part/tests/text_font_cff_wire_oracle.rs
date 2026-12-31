//! The CFF path of text-font.js `parseFont` / `layoutText` against the JS: `node tests/oracle_js/text_font_cff_wire.mjs <partcraft-0.17.0>/app > tests/data/text_font_cff_wire_oracle.json`
//! on the fonts of `text_font_cff_oracle.json`: units per em, cap height, digit width, kerning pairs, the outline of every
//! printable ASCII code point, three layouts; a font the JS refuses is refused here.

use cc_part::text_font::{Font, layout_record};
use serde_json::{Value, json};

const FONTS: &str = include_str!("data/text_font_cff_oracle.json");
const WANT: &str = include_str!("data/text_font_cff_wire_oracle.json");

fn hex(h: &str) -> Vec<u8> {
    (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).collect()
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

#[test]
fn cff_fonts_load_and_lay_out_like_the_js() {
    let fonts: Value = serde_json::from_str(FONTS).expect("fonts");
    let want: Vec<Value> = serde_json::from_str(WANT).expect("want");
    let cases = fonts["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), want.len());
    let mut bad: Vec<String> = Vec::new();
    let mut loaded = 0;
    for (c, w) in cases.iter().zip(&want) {
        let name = c["name"].as_str().unwrap_or("?");
        assert_eq!(w["name"].as_str(), Some(name));
        let bytes = hex(c["font"].as_str().unwrap_or(""));
        let font = Font::parse_cff(&bytes);
        if w.get("threw").is_some() {
            if font.is_ok() {
                bad.push(format!("{name}: the JS refuses this font"));
            }
            continue;
        }
        let font = match font {
            Ok(f) => f,
            Err(e) => {
                bad.push(format!("{name}: refused: {e}"));
                continue;
            }
        };
        loaded += 1;
        if w["upem"].as_u64() != u64::try_from(font.ttf.units_per_em()).ok()
            || !close(w["cap"].as_f64().unwrap_or(f64::NAN), font.cap_height)
        {
            bad.push(format!("{name}: upem / cap"));
        }
        if w["digit"].as_u64() != u64::try_from(font.digit_width).ok() || w["kern"].as_u64() != u64::try_from(font.kern_pairs).ok() {
            bad.push(format!("{name}: digit / kern"));
        }
        let outs = w["outs"].as_array().expect("outs");
        for (cp, o) in w["cps"].as_array().expect("cps").iter().zip(outs) {
            let cp = u32::try_from(cp.as_u64().unwrap_or(0)).unwrap_or(0);
            match (font.outline(cp), o.get("threw")) {
                (Err(_), Some(_)) => {}
                (Ok(r), None) => {
                    let (mut n, mut sx, mut sy) = (0u64, 0.0, 0.0);
                    for l in &r.loops {
                        for p in l {
                            n += 1;
                            sx += p[0];
                            sy += p[1];
                        }
                    }
                    let ok = o["loops"].as_u64() == u64::try_from(r.loops.len()).ok()
                        && o["n"].as_u64() == Some(n)
                        && o["adv"].as_u64() == u64::try_from(r.advance).ok()
                        && o["has"].as_bool() == Some(r.has)
                        && close(o["sx"].as_f64().unwrap_or(f64::NAN), sx)
                        && close(o["sy"].as_f64().unwrap_or(f64::NAN), sy);
                    if !ok {
                        bad.push(format!("{name}: outline of {cp}"));
                    }
                }
                _ => bad.push(format!("{name}: outline of {cp} threw / not")),
            }
        }
        let lay = |text: &str, align: &str, tracking: f64| -> Value {
            let rec = json!({ "text": text, "size": 10, "align": align, "tracking": tracking });
            match layout_record(&font, &rec) {
                Ok(l) => json!({ "loops": l.len(), "n": l.iter().map(Vec::len).sum::<usize>(), "s": l.iter().flatten().sum::<f64>() }),
                Err(e) => json!({ "threw": e }),
            }
        };
        for (i, got) in [lay("AB", "left", 0.0), lay("Hello 123", "center", 0.0), lay("A\nB", "left", 5.0)].iter().enumerate() {
            let w = &w["lay"][i];
            if w.get("threw").is_some() || got.get("threw").is_some() {
                if w.get("threw").is_some() != got.get("threw").is_some() {
                    bad.push(format!("{name}: layout {i} threw / not"));
                }
                continue;
            }
            if w["loops"] != got["loops"]
                || w["n"] != got["n"]
                || !close(w["s"].as_f64().unwrap_or(f64::NAN), got["s"].as_f64().unwrap_or(f64::NAN))
            {
                bad.push(format!("{name}: layout {i}"));
            }
        }
    }
    assert!(loaded > 40, "only {loaded} fonts loaded");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
