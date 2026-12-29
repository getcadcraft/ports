//! legacy_text.rs (legacy-text.js; CadCraft 0.17.0) against the JavaScript. `tests/data/legacy_text_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node legacy_text_oracle.mjs > legacy_text_oracle.json` (byteOf, decodeLegacy for both encodings on
//! 250 strings, profileOf on 33 font names, convertText with and without a forced profile, displayOf plain and rich).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_cad_geom::legacy_text::*;
use cc_cad_geom::mtext::rich_of;
use serde_json::Value;

const ORACLE: &str = include_str!("data/legacy_text_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn opt(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_string)
}
fn text_of(v: &Value) -> LegacyText {
    LegacyText { s: opt(v, "s").unwrap(), mt: opt(v, "mt"), font: opt(v, "font") }
}

#[test]
fn byte_of_and_lower_byte() {
    let o = oracle();
    for r in o["byteOf"].as_array().unwrap() {
        let (c, b) = (r[0].as_u64().unwrap() as u32, r[1].as_i64().unwrap() as i32);
        assert_eq!(byte_of(c), b, "byteOf {c}");
    }
    for r in o["lower"].as_array().unwrap() {
        assert_eq!(lower_byte(r[0].as_i64().unwrap() as i32), r[1].as_i64().unwrap() as i32);
    }
}

#[test]
fn decode_both_encodings() {
    let o = oracle();
    let reg = Registry::new();
    let rows = o["decode"].as_array().unwrap();
    assert!(rows.len() > 1000);
    for r in rows {
        let (s, id, upper) = (r["s"].as_str().unwrap(), r["id"].as_str().unwrap(), r["upper"].as_bool().unwrap());
        assert_eq!(reg.decode_legacy(s, id, upper), r["r"].as_str().unwrap(), "{s:?} {id} {upper}");
    }
}

#[test]
fn profile_of_font_names() {
    let o = oracle();
    let reg = Registry::new();
    for r in o["profile"].as_array().unwrap() {
        let n = r["n"].as_str().unwrap();
        let got = reg.profile_of(n);
        match (&r["r"], got) {
            (Value::Null, None) => {}
            (w, Some(h)) => {
                let p = &reg.legacy_profiles()[h.idx];
                assert_eq!(p.id, w["id"].as_str().unwrap(), "{n:?}");
                assert_eq!(h.upper, w["upper"].as_bool().unwrap(), "{n:?}");
                let last = n.rsplit(['\\', '/']).next().unwrap();
                assert_eq!((p.unicode_font)(&bare(last)), w["uf"].as_str().unwrap(), "{n:?}");
            }
            (w, g) => panic!("{n:?}: want {w}, got {g:?}"),
        }
    }
    let tc = reg.legacy_profiles().iter().find(|p| p.id == "tcvn3").unwrap();
    for r in o["uf"].as_array().unwrap() {
        assert_eq!((tc.unicode_font)(r[0].as_str().unwrap()), r[1].as_str().unwrap());
    }
}

#[test]
fn convert_and_display_texts() {
    let o = oracle();
    let reg = Registry::new();
    let (mut conv, mut disp) = (0, 0);
    for r in o["texts"].as_array().unwrap() {
        let e = text_of(&r["e"]);
        if r.get("display").is_some() {
            let sf = style_font_of(&r["e"]);
            let rich = rich_of(e.mt.as_deref(), &e.s);
            assert_eq!(rich.is_some(), r["hasRich"].as_bool().unwrap(), "{e:?}");
            let plain = display_of(&reg, &e, sf, None);
            match (&r["display"], plain) {
                (Value::Null, None) => {}
                (w, Some(d)) => assert_eq!(d.s, w["s"].as_str().unwrap(), "{e:?}"),
                (w, g) => panic!("{e:?}: display want {w}, got {:?}", g.map(|d| d.s)),
            }
            let dr = display_of(&reg, &e, sf, rich.as_ref());
            match (&r["displayRich"], dr) {
                (Value::Null, None) => {}
                (w, Some(d)) => {
                    assert_eq!(d.s, w["s"].as_str().unwrap(), "{e:?}");
                    match (&w["rich"], d.rich) {
                        (Value::Null, None) => {}
                        (Value::Array(a), Some(rr)) => {
                            let got: Vec<&str> = rr.segs.iter().map(|g| g.text.as_str()).collect();
                            let want: Vec<&str> = a.iter().map(|x| x.as_str().unwrap_or("")).collect();
                            assert_eq!(got, want, "{e:?}");
                        }
                        (a, b) => panic!("{e:?}: rich {a} vs {}", b.is_some()),
                    }
                }
                (w, g) => panic!("{e:?}: displayRich want {w}, got {:?}", g.map(|d| d.s)),
            }
            disp += 1;
            continue;
        }
        let sf = r["sf"].as_str().unwrap();
        let force = match &r["force"] {
            Value::Null => None,
            f => reg.index_of(f["id"].as_str().unwrap()).map(|idx| Hit { idx, upper: f["upper"].as_bool().unwrap() }),
        };
        let (nv, id) = convert_text(&reg, &e, sf, force);
        let want = &r["r"];
        match &want["nv"] {
            Value::Null => assert!(nv.is_none(), "{e:?} force {force:?}: got {nv:?}"),
            w => assert_eq!(nv.as_ref(), Some(&text_of(w)), "{e:?} force {force:?}"),
        }
        assert_eq!(id, want["id"].as_str().map(str::to_string), "{e:?} force {force:?}");
        conv += 1;
    }
    assert!(conv >= 100 && disp >= 25);
}

fn style_font_of(e: &Value) -> &'static str {
    match e.get("style").and_then(Value::as_str).unwrap_or("Standard") {
        "Viet" => ".VnTime",
        "VietH" => ".VnTimeH",
        "Vni" => "VNI-Times",
        "Standard" => "Arial",
        _ => "",
    }
}
