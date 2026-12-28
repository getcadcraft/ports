//! shx.rs (shx.js, 0.17.0) against the JavaScript: `tests/data/shx_oracle.json` came from `shx_oracle.mjs` (fonts built in the script
//! from the published byte codes, plus 160 seeded random shapes and the error cases).

use cc_cad_geom::shx::*;
use serde_json::Value;

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn bytes(v: &Value) -> Vec<u8> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect()
}
fn strokes_eq(a: &[Vec<f64>], b: &Value, what: &str) {
    let b = b.as_array().unwrap();
    assert_eq!(a.len(), b.len(), "stroke count {what}");
    for (s, t) in a.iter().zip(b) {
        let t = t.as_array().unwrap();
        assert_eq!(s.len(), t.len(), "stroke length {what}");
        for (x, y) in s.iter().zip(t) {
            close(*x, num(y), what);
        }
    }
}
fn glyph_eq(g: &Glyph, j: &Value, what: &str) {
    strokes_eq(&g.strokes, &j["strokes"], what);
    close(g.end_x, num(&j["endX"]), what);
    close(g.end_y, num(&j["endY"]), what);
    assert_eq!(g.bad.as_deref(), j["bad"].as_str(), "bad {what}");
}

#[test]
fn shx_matches() {
    let w: Value = serde_json::from_str(include_str!("data/shx_oracle.json")).unwrap();
    for (k, e) in w["bad"].as_object().unwrap() {
        let r = parse_shx(&bytes(&e["bytes"]));
        match (&r, e["r"]["err"].as_str()) {
            (Err(a), Some(b)) => assert_eq!(a.0, b, "{k}"),
            (Ok(f), None) => assert_eq!(f.shapes.len() as u64, e["r"]["shapes"].as_u64().unwrap(), "{k}"),
            _ => panic!("{k}: {r:?} vs {}", e["r"]),
        }
    }
    let strs: Vec<&str> = w["strs"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    let chars: Vec<char> = w["chars"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().chars().next().unwrap()).collect();
    let shapes_font = parse_shx(&bytes(&w["fonts"]["shapes"]["bytes"])).unwrap();
    let big_font = parse_shx(&bytes(&w["fonts"]["big"]["bytes"])).unwrap();
    let code_of = |f: &ShxFont, ch: char| u32::from(ch) + u32::from(f.shapes.contains_key(&(u32::from(ch) + 1)));
    for (name, rec) in w["fonts"].as_object().unwrap() {
        let f = parse_shx(&bytes(&rec["bytes"])).unwrap();
        let jf = &rec["font"];
        let kind = match f.kind {
            ShxKind::Shapes => "shapes",
            ShxKind::Unifont => "unifont",
            ShxKind::Bigfont => "bigfont",
        };
        assert_eq!(
            (kind, f.name.as_str(), u64::from(f.above), u64::from(f.below), u64::from(f.modes)),
            (
                jf["kind"].as_str().unwrap(),
                jf["name"].as_str().unwrap(),
                jf["above"].as_u64().unwrap(),
                jf["below"].as_u64().unwrap(),
                jf["modes"].as_u64().unwrap()
            ),
            "{name}"
        );
        assert_eq!(f.width.map(u64::from), jf["width"].as_u64(), "{name} width");
        assert_eq!(f.ranges.len(), jf["ranges"].as_array().unwrap().len(), "{name}");
        let mut codes: Vec<u32> = f.shapes.keys().copied().collect();
        codes.sort_unstable();
        assert_eq!(codes, jf["codes"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect::<Vec<_>>(), "{name}");
        for (c, g) in rec["glyphCodes"].as_array().unwrap().iter().zip(rec["glyphs"].as_array().unwrap()) {
            let code = c.as_u64().unwrap() as u32;
            match (glyph_strokes(&f, code), g.is_null()) {
                (None, true) => {}
                (Some(a), false) => glyph_eq(&a, g, &format!("{name} glyph {code}")),
                (a, b) => panic!("{name} glyph {code}: {a:?} vs null={b}"),
            }
        }
        for (i, ch) in chars.iter().enumerate() {
            assert_eq!(default_code(&f, *ch), rec["defaultCode"][i].as_u64().unwrap() as u32, "{name} defaultCode {ch:?}");
        }
        let fb = if name == "uni" {
            Some(&shapes_font)
        } else if name == "shapes2" {
            Some(&big_font)
        } else {
            None
        };
        for (oi, on) in rec["optsNames"].as_array().unwrap().iter().enumerate() {
            let o = match on.as_str().unwrap() {
                "none" => ShxOpts::default(),
                "reverse" => ShxOpts { reverse: true, ..Default::default() },
                "widthOnly" => ShxOpts { width_only: true, ..Default::default() },
                "codeOf" => ShxOpts { code_of: Some(&code_of), ..Default::default() },
                "fallback" => ShxOpts { fallback: fb, ..Default::default() },
                other => panic!("{other}"),
            };
            for (ci, ch) in chars.iter().enumerate() {
                let tag = format!("{name} {on} char {ch:?}");
                let want = &rec["charGlyph"][oi][ci];
                match (char_glyph(&f, *ch, &o), want.is_null()) {
                    (None, true) => {}
                    (Some(c), false) => {
                        glyph_eq(&c.g, want, &tag);
                        close(c.k, num(&want["k"]), &tag);
                        assert_eq!(c.missing, want["missing"].as_bool().unwrap(), "{tag}");
                    }
                    (a, b) => panic!("{tag}: {a:?} vs null={b}"),
                }
                close(char_advance(&f, *ch, &o), num(&rec["charAdvance"][oi][ci]), &format!("charAdvance {tag}"));
            }
            for (si, s) in strs.iter().enumerate() {
                let tag = format!("{name} {on} text {s:?}");
                let t = text_strokes(&f, s, 2.5, &o);
                let want = &rec["textStrokes"][oi][si];
                strokes_eq(&t.strokes, &want["strokes"], &tag);
                close(t.advance, num(&want["advance"]), &tag);
                assert_eq!(t.missing as u64, want["missing"].as_u64().unwrap(), "{tag}");
                close(text_advance(&f, s, 3.0, &o), num(&rec["textAdvance"][oi][si]), &format!("textAdvance {tag}"));
            }
        }
    }
}
