//! `shop_017` (sadSize, bendNotes, rollNotes, asmsOf, asmText of shop.js of DetailCraft 0.17.0) against the JS under node: the assemblies of every part row of
//! the ten models of tests/data/solidview_017_{a,b,c}.json and of one of columns in several assemblies, asmText at several widths, made-up lists of bends and
//! of roll figures. Oracle: `DC_APP=<0.17.0 app folder> MC_APP=<same> node --import ./reg-more.mjs o_shop_helpers.mjs shop_helpers_017_oracle.json
//! solidview_017_a.json solidview_017_b.json solidview_017_c.json`; reg-more.mjs is the echo stub of i18n (`key#[["name","value"]]`) with `sheet.field.more`
//! in its English words, as the Rust catalog has it; words the Rust catalog lacks come as the key.

mod common;
use cc_detail::build::build_017;
use cc_detail::marks::mark_parts;
use cc_detail::model::read_model_json;
use cc_detail::shop_017::{Asms, BendNote, RollNote, asm_text, asms_of, bend_notes, numeric_cmp, roll_notes, sad_size};
use serde_json::Value;

fn key(s: &str) -> &str {
    s.split_once('#').map_or(s, |p| p.0)
}
fn asms_of_json(v: &Value) -> Asms {
    match v.as_array() {
        Some(a) => Asms::Many(a.iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_u64().unwrap_or(0) as usize)).collect()),
        None => Asms::One(v.as_str().unwrap_or("").to_string()),
    }
}
fn load() -> Value {
    serde_json::from_str(include_str!("data/shop_helpers_017_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn assemblies_of_each_part_row() {
    let o = load();
    let mut many = 0;
    for m in o["models"].as_array().cloned().unwrap_or_default() {
        let name = m["name"].as_str().unwrap_or("");
        let Ok((state, _)) = read_model_json(m["text"].as_str().unwrap_or("")) else { panic!("{name}: read") };
        let built = build_017(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        let marks = mark_parts(&built, 0.5, false);
        let rows = m["rows"].as_array().cloned().unwrap_or_default();
        assert_eq!(marks.parts.len(), rows.len(), "{name}: rows");
        for (row, want) in marks.parts.iter().zip(&rows) {
            assert_eq!(row.mark, want["mark"].as_str().unwrap_or(""), "{name}: mark");
            let a = asms_of(&marks, row);
            assert_eq!(a, asms_of_json(&want["asms"]), "{name} {}: asmsOf", row.mark);
            many += usize::from(matches!(a, Asms::Many(_)));
            for (i, (room, h)) in [(86.0, 3.0), (30.0, 3.0), (12.0, 3.0)].into_iter().enumerate() {
                assert_eq!(asm_text(&a, room, h), want["text"][i].as_str().unwrap_or(""), "{name} {}: asmText {room}", row.mark);
            }
        }
    }
    assert_eq!(many, 1);
}

#[test]
fn words_of_lists() {
    let o = load();
    let many = asms_of_json(&o["many"]);
    for t in o["texts"].as_array().cloned().unwrap_or_default() {
        assert_eq!(
            asm_text(&many, t["room"].as_f64().unwrap_or(0.0), t["h"].as_f64().unwrap_or(0.0)),
            t["text"].as_str().unwrap_or(""),
            "{t}"
        );
    }
    for s in o["sad"].as_array().cloned().unwrap_or_default() {
        assert_eq!(sad_size(s["v"].as_f64().unwrap_or(0.0)), s["s"].as_str().unwrap_or(""), "sadSize {s}");
    }
    for b in o["bends"].as_array().cloned().unwrap_or_default() {
        let list: Vec<BendNote> = b["l"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|q| BendNote {
                at: q["at"].as_f64().unwrap_or(0.0),
                angle: q["angle"].as_f64().unwrap_or(0.0),
                r: q["r"].as_f64().unwrap_or(0.0),
            })
            .collect();
        let got = bend_notes(&list);
        let want = b["notes"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(&want) {
            // the Rust catalog has no 0.17 shopdwg.* keys: the key stands alone, as the JS stub's echo before its fills
            assert_eq!(g, key(w.as_str().unwrap_or("")));
        }
    }
    let rolls = o["rolls"].as_array().cloned().unwrap_or_default();
    assert_eq!(rolls.len(), 6);
    for r in &rolls {
        let q = &r["r"];
        let got = roll_notes(
            &RollNote {
                r: q["R"].as_f64().unwrap_or(0.0),
                axis: q["axis"].as_str().unwrap_or(""),
                side: q["side"].as_f64().unwrap_or(0.0),
                chord: q["chord"].as_f64().unwrap_or(0.0),
                rise: q["rise"].as_f64().unwrap_or(0.0),
                dev: q["dev"].as_f64().unwrap_or(0.0),
            },
            r["room"].as_f64().unwrap_or(0.0),
        );
        let want = r["lines"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{r}");
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(g, key(w.as_str().unwrap_or("")), "{r}");
        }
    }
}

#[test]
fn marks_sort_numbers_by_value() {
    use std::cmp::Ordering::{Equal, Greater, Less};
    assert_eq!(numeric_cmp("B2", "B10"), Less);
    assert_eq!(numeric_cmp("B10", "B2"), Greater);
    assert_eq!(numeric_cmp("B1", "C1"), Less);
    assert_eq!(numeric_cmp("B1", "B1"), Equal);
    assert_eq!(numeric_cmp("B1", "B1A"), Less);
}
