//! `drawings_017` (wsz, weldLook, weldWords, holeSpot, rolledBand of drawings.js of DetailCraft 0.17.0) against the JS under node, for every part and weld of the
//! ten models of tests/data/solidview_017_{a,b,c}.json. Oracle: `DC_APP=<0.17.0 app folder> MC_APP=<same> node --import ./reg.mjs o_draw_helpers.mjs
//! drawings_helpers_017_oracle.json solidview_017_a.json solidview_017_b.json solidview_017_c.json` (the JS i18n is the echo stub `key#[["name","value"]]`; the
//! mark of a part is `M` + its place in the build; rolledBand is seen in plan and in elevation, over the whole part and over a piece of it).

mod common;
use cc_detail::build::build_017;
use cc_detail::drawings_017::{hole_spot, rolled_band, weld_look, weld_words, wsz};
use cc_detail::model::read_model_json;
use common::deq;
use serde_json::{Value, json};

/// The words come through the catalog when it has the key, else as the key: the key is compared, and every plain fill the JS gave is in the text.
fn same_words(got: &str, want: &str, name: &str) {
    let (key, fills) = want.split_once('#').unwrap_or((want, "[]"));
    let fills: Vec<Vec<String>> = serde_json::from_str(fills).unwrap_or_default();
    if got == key {
        return;
    }
    assert!(!got.contains('#'), "{name}: {got} vs {want}");
    for f in &fills {
        let (k, v) = (f.first().map_or("", String::as_str), f.get(1).map_or("", String::as_str));
        // the weld's `where` is a key in the JS (the echo stub) and its text in the Rust build; the marks of `between` are on both sides of the word `to`
        if k == "where" || v.contains('#') {
            continue;
        }
        for part in v.split(" sheet.weld.to ") {
            assert!(got.contains(part), "{name}: {got} lacks {part} ({want})");
        }
    }
}

#[test]
fn helpers_as_the_js_gives_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/drawings_helpers_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 10);
    let (mut holes, mut welds, mut bands) = (0, 0, 0);
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let Ok((state, _)) = read_model_json(c["text"].as_str().unwrap_or("")) else { panic!("{name}: read") };
        let built = build_017(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        for s in c["spots"].as_array().cloned().unwrap_or_default() {
            let part = built.get(s["part"].as_str().unwrap_or("")).expect("part");
            let h = &part.holes[s["i"].as_u64().unwrap_or(0) as usize];
            let g = hole_spot(&part.profile, &h.face, h.y, h.wall);
            let got = json!({ "u": g.u, "v": g.v, "axis": g.axis.to_string(), "t": g.t, "steel": g.steel });
            deq(&got, &s["spot"], &format!("{name} hole {}", s["i"]));
            holes += 1;
        }
        let ws = c["welds"].as_array().cloned().unwrap_or_default();
        assert_eq!(built.welds.len(), ws.len(), "{name}: welds");
        let mark = |id: &str| built.parts.iter().position(|p| p.id == id).map(|i| format!("M{}", i + 1));
        for (w, e) in built.welds.iter().zip(&ws) {
            assert_eq!(wsz(w.size), e["size"].as_str().unwrap_or(""), "{name}: wsz");
            let l = weld_look(w);
            let want = &e["look"];
            assert_eq!(
                (l.all_around, l.both, l.pending, l.cjp.is_some(), l.pjp.is_some()),
                (
                    want["allAround"].as_bool().unwrap_or(false),
                    want["both"].as_bool().unwrap_or(false),
                    want["pending"].as_bool().unwrap_or(false),
                    !want["cjp"].is_null(),
                    !want["pjp"].is_null()
                ),
                "{name}: look"
            );
            same_words(&weld_words(w, &mark), e["words"].as_str().unwrap_or(""), name);
            welds += 1;
        }
        for b in c["bands"].as_array().cloned().unwrap_or_default() {
            let part = built.get(b["part"].as_str().unwrap_or("")).expect("part");
            let plan = b["view"] == "plan";
            let p = move |q: [f64; 3]| if plan { [q[0], q[1]] } else { [q[0], q[2]] };
            let g = rolled_band(part, b["a"].as_f64().unwrap_or(0.0), b["b"].as_f64().unwrap_or(0.0), &p).expect("rolled");
            let got = json!({ "center": g.center, "loop": g.loop_, "width": g.width, "corners": g.corners });
            deq(&got, &b["band"], &format!("{name} band {} {}", b["part"], b["view"]));
            bands += 1;
        }
    }
    assert!(holes >= 60 && welds >= 11 && bands == 20, "{holes} {welds} {bands}");
}
