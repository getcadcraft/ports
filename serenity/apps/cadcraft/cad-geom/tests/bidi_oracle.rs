//! bidi.rs (report/bidi.js, 0.17.0) against the JavaScript: `tests/data/bidi_oracle.json` came from `bidi_oracle.mjs`.

use cc_cad_geom::bidi::*;
use serde_json::Value;

fn u(v: &Value) -> u32 {
    v.as_u64().unwrap() as u32
}
fn has_fn(name: &str) -> Option<Box<dyn Fn(u32) -> bool>> {
    match name {
        "all" => None,
        "noPres" => Some(Box::new(|cp| cp < 0xFB00)),
        "mod3" => Some(Box::new(|cp| !((0xFE80..=0xFEFC).contains(&cp) && cp % 3 == 0))),
        _ => Some(Box::new(|_| false)),
    }
}

#[test]
fn bidi_matches() {
    let w: Value = serde_json::from_str(include_str!("data/bidi_oracle.json")).unwrap();
    let strs: Vec<&str> = w["strs"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    let dirs: Vec<Option<&str>> = vec![None, Some("rtl"), Some("ltr")];
    let hnames: Vec<&str> = w["has"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    for (i, s) in strs.iter().enumerate() {
        let fs = match w["firstStrong"][i].as_str() {
            Some("rtl") => Some(true),
            Some("ltr") => Some(false),
            _ => None,
        };
        assert_eq!(first_strong(s), fs, "firstStrong {s:?}");
        for (di, d) in dirs.iter().enumerate() {
            let (lv, base, rtl) = bidi_levels(s, *d);
            let e = &w["bidiLevels"][i][di];
            let want: Vec<u32> = e["levels"].as_array().unwrap().iter().map(u).collect();
            assert_eq!(
                (lv, u64::from(base), rtl),
                (want, e["base"].as_u64().unwrap(), e["rtl"].as_bool().unwrap()),
                "bidiLevels {s:?} {d:?}"
            );
            for (hi, hn) in hnames.iter().enumerate() {
                let h = has_fn(hn);
                let o = VisualOpts { dir: *d, has: h.as_deref(), ..Default::default() };
                let v = visual_line(s, &o);
                let e = &w["visual"][i][di][hi];
                assert_eq!(v.text, e["text"].as_str().unwrap(), "visual {s:?} {d:?} {hn}");
                assert_eq!(v.rtl, e["rtl"].as_bool().unwrap(), "visual rtl {s:?} {d:?} {hn}");
                let want: Vec<(String, u32)> =
                    e["pieces"].as_array().unwrap().iter().map(|p| (p["text"].as_str().unwrap().to_string(), u(&p["level"]))).collect();
                assert_eq!(v.pieces, want, "visual pieces {s:?} {d:?} {hn}");
            }
        }
        let v = visual_line(s, &VisualOpts { no_shape: true, ..Default::default() });
        assert_eq!(v.text, w["visualNoShape"][i]["text"].as_str().unwrap(), "noShape {s:?}");
        for (hi, hn) in hnames.iter().enumerate() {
            let h = has_fn(hn);
            assert_eq!(shape_arabic(s, h.as_deref(), "", ""), w["shape"][i][hi].as_str().unwrap(), "shape {s:?} {hn}");
        }
    }
    for e in w["shapeAround"].as_array().unwrap() {
        assert_eq!(
            shape_arabic(e["s"].as_str().unwrap(), None, e["b"].as_str().unwrap(), e["a"].as_str().unwrap()),
            e["r"].as_str().unwrap(),
            "{e}"
        );
    }
    for e in w["reorder"].as_array().unwrap() {
        let lv: Vec<(u32, usize)> = e["lv"].as_array().unwrap().iter().enumerate().map(|(i, l)| (u(l), i)).collect();
        let got: Vec<u64> = reorder_by_level(&lv, |x| x.0).iter().map(|x| x.1 as u64).collect();
        let want: Vec<u64> = e["r"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
        assert_eq!(got, want, "reorder {e}");
    }
    for e in w["joins"].as_array().unwrap() {
        assert_eq!(joins_across(u(&e["a"]), u(&e["b"])), e["r"].as_bool().unwrap(), "{e}");
    }
    let mut h: i32 = 0x811c9dc5u32 as i32;
    let mut counts = std::collections::BTreeMap::new();
    for c in 0..=0x10ffffu32 {
        if (0xd800..=0xdfff).contains(&c) {
            continue;
        }
        let k = bidi_class(c).name();
        *counts.entry(k).or_insert(0u64) += 1;
        let b = k.as_bytes();
        let mix = (i32::from(b[0])).wrapping_mul(31).wrapping_add((b.len() as i32) * 7).wrapping_add(b.get(1).map_or(0, |x| i32::from(*x)));
        h = (h ^ mix).wrapping_mul(16777619);
    }
    let wc = &w["bidiClassHash"];
    assert_eq!(h as u32 as u64, wc["h"].as_u64().unwrap(), "bidiClass hash over all code points");
    for (k, n) in &counts {
        assert_eq!(*n, wc["counts"][*k].as_u64().unwrap(), "count {k}");
    }
    for e in w["bidiClassSample"].as_array().unwrap() {
        assert_eq!(bidi_class(u(&e[0])).name(), e[1].as_str().unwrap());
    }
}
