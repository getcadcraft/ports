//! font.rs (font.js, 0.17.0, no page measurers) against the JavaScript: `tests/data/font_oracle.json` came from `font_oracle.mjs`.

use cc_cad_geom::font::*;
use serde_json::Value;

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

#[test]
fn font_matches() {
    let w: Value = serde_json::from_str(include_str!("data/font_oracle.json")).unwrap();
    for (i, s) in w["strs"].as_array().unwrap().iter().enumerate() {
        let s = s.as_str().unwrap();
        close(advance_b(s, false), f(&w["advance"][i][0]), &format!("advance {s:?}"));
        close(advance_b(s, true), f(&w["advance"][i][1]), &format!("advance bold {s:?}"));
        close(advance(s), f(&w["advance"][i][0]), "advance");
    }
    for e in w["charAdvance"].as_array().unwrap() {
        let c = e[0].as_str().unwrap().chars().next().unwrap();
        close(char_advance_b(c, false), f(&e[1]), &format!("charAdvance {c:?}"));
        close(char_advance_b(c, true), f(&e[2]), &format!("charAdvance bold {c:?}"));
    }
    for (i, n) in w["names"].as_array().unwrap().iter().enumerate() {
        let name: Option<&str> = n.as_str();
        let s = name.unwrap_or("");
        let missing = name.is_none();
        let want_fn = w["fontName"][i].as_str().map(str::to_string);
        // undefined / null names read as '' (String(name ?? ''))
        assert_eq!(font_name(s), want_fn, "fontName {n}");
        let fam = &w["familyOf"][i];
        assert_eq!(family_of(s, None), fam[0].as_str().map(str::to_string), "familyOf {n}");
        assert_eq!(family_of(s, Some("fb")), fam[1].as_str().map(str::to_string), "familyOf fb {n}");
        assert_eq!(font_installed(s), w["fontInstalled"][i].as_bool(), "fontInstalled {n}");
        let a = &w["advanceIn"][i];
        let nm = if missing { None } else { Some(s) };
        close(advance_in(nm, "Hello Wörld", false), f(&a[0]), &format!("advanceIn {n}"));
        close(advance_in(nm, "Hello Wörld", true), f(&a[1]), &format!("advanceIn bold {n}"));
        close(advance_in(nm, "שלום a", false), f(&a[2]), &format!("advanceIn rtl {n}"));
        let v = &w["avgCharOf"][i];
        close(avg_char_of(nm, false), f(&v[0]), &format!("avgCharOf {n}"));
        close(avg_char_of(nm, true), f(&v[1]), &format!("avgCharOf bold {n}"));
        close(cap_of(nm), f(&w["capOf"][i]), &format!("capOf {n}"));
    }
    for e in w["bearingsOf"].as_array().unwrap() {
        assert_eq!((f(&e["l"]), f(&e["r"])), bearings_of(None, "A", false));
    }
    for e in w["inkRise"].as_array().unwrap() {
        close(ink_rise(e["n"].as_str(), e["s"].as_str().unwrap()), f(&e["r"]), &format!("inkRise {e}"));
    }
    for (i, p) in w["fontList"].as_array().unwrap().iter().enumerate() {
        assert_eq!((FONT_LIST[i].0, FONT_LIST[i].1), (p[0].as_str().unwrap(), p[1].as_str().unwrap()));
    }
}
