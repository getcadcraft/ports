//! `shopSet` (shop.js), `effectiveBoltClass` (joint-check.js) and `needsFont` (pdf.js) against the JS run under node. Oracle data:
//! tests/data/shop_set_oracle.json (`node ss.mjs`: imports model.js, build.js, marks.js and shop.js, builds two like beams, a
//! column and a shaped plate and makes the set), tests/data/bolt_class_oracle.json (`node bf.mjs`: 7 models × 9 param sets) and
//! tests/data/needs_font_oracle.json (`node nfo.mjs`: pdf.js's `needsFont`, which the module does not export, as its source runs
//! on the module's own `winAnsi`).

use cc_detail::display::{Item, List};
use cc_detail::joint_check::effective_bolt_class;
use cc_detail::model::{Model, starter_state};
use cc_detail::pdf::needs_font;
use cc_detail::shop::{Info, shop_set};
use serde_json::{Value, json};

fn load(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

#[test]
fn a_shop_set_has_a_sheet_per_part_mark() {
    let o = load(include_str!("data/shop_set_oracle.json"));
    let mut m = Model::new(starter_state("S"));
    let add = |m: &mut Model, v: Value| {
        m.change("add", |tx| tx.add_member(Some(&v))).map(|_| ()).map_err(|e| format!("{e:?}")).unwrap_or(());
    };
    add(&mut m, json!({ "type": "beam", "profile": "W12x26", "material": "A992", "start": [0, 0, 3000], "end": [4000, 0, 3000] }));
    add(&mut m, json!({ "type": "beam", "profile": "W12x26", "material": "A992", "start": [0, 3000, 3000], "end": [4000, 3000, 3000] }));
    add(&mut m, json!({ "type": "column", "profile": "W10x33", "material": "A992", "start": [0, 0, 0], "end": [0, 0, 3000] }));
    add(
        &mut m,
        json!({ "type": "plate", "profile": "PL12x200", "material": "S355", "start": [0, 0, 0], "end": [1000, 0, 0], "outline": { "pts": [[0, -100], [1000, -100], [1000, 100], [0, 0]] } }),
    );
    let built = cc_detail::build::build(&m.state).expect("build");
    let marks = cc_detail::marks::mark_parts(&built, 1.0, false);
    let want: Vec<(String, f64)> = o["marks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| (r[0].as_str().unwrap_or("").to_string(), r[1].as_f64().unwrap_or(0.0)))
        .collect();
    assert_eq!(marks.parts.iter().map(|p| (p.mark.clone(), p.count as f64)).collect::<Vec<_>>(), want);
    let info = Info { model: "Test".into(), date: "2026-12-26".into(), paper: "A3".into(), ..Info::default() };
    let set = shop_set(&built, &marks, &info, None);
    assert_eq!(
        set.refused,
        o["refused"].as_array().cloned().unwrap_or_default().iter().map(|v| v.as_str().unwrap_or("").to_string()).collect::<Vec<_>>()
    );
    let sheets = o["sheets"].as_array().cloned().unwrap_or_default();
    assert_eq!(set.sheets.len(), sheets.len());
    for (i, (g, w)) in set.sheets.iter().zip(&sheets).enumerate() {
        assert_eq!(
            (g.mark.as_str(), g.part_id.as_str(), g.profile_name.as_str()),
            (w["mark"].as_str().unwrap_or("?"), w["partId"].as_str().unwrap_or("?"), w["profileName"].as_str().unwrap_or("?"))
        );
        assert_eq!((g.count, g.length), (w["count"].as_f64().unwrap_or(-1.0), w["length"].as_f64().unwrap_or(-1.0)));
        assert_eq!(
            g.ids,
            w["ids"].as_array().cloned().unwrap_or_default().iter().map(|v| v.as_str().unwrap_or("").to_string()).collect::<Vec<_>>()
        );
        assert_eq!(g.shop.items.len() as u64, w["items"].as_u64().unwrap_or(0), "items of {}", g.mark);
        // the title block says which sheet of the set this is (the catalog text of "shopdwg.sheet-of")
        let texts: Vec<&str> =
            g.shop.items.iter().filter_map(|it| if let Item::Text { s, .. } = it { Some(s.as_str()) } else { None }).collect();
        let n = format!("{}", i + 1);
        assert!(
            texts.iter().any(|s| s.contains(&n) && s.contains(&format!("{}", sheets.len())) && s.ends_with("A3")),
            "sheet {n} of {}: {texts:?}",
            sheets.len()
        );
    }
}

#[test]
fn bolt_class_follows_the_design_code() {
    let o = load(include_str!("data/bolt_class_oracle.json"));
    let states = o["states"].as_array().cloned().unwrap_or_default();
    let params = o["params"].as_array().cloned().unwrap_or_default();
    let rows = o["out"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 7 * 9);
    for r in &rows {
        let (si, pi) = (r["si"].as_u64().unwrap_or(0) as usize, r["pi"].as_u64().unwrap_or(0) as usize);
        let st = states.get(si).cloned().unwrap_or(Value::Null);
        let p = params.get(pi).filter(|v| **v != json!("@undef"));
        assert_eq!(effective_bolt_class(&st, p), r["v"].as_str().unwrap_or("?"), "state {st} params {p:?}");
    }
}

#[test]
fn a_font_is_needed_for_characters_the_standard_one_lacks() {
    let o = load(include_str!("data/needs_font_oracle.json"));
    let rows = o.as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 8);
    for r in &rows {
        let lists: Vec<List> = r["c"]["lists"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|l| List {
                w: 0.0,
                h: 0.0,
                items: l["items"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|it| match it["k"].as_str() {
                        Some("text") => Some(Item::Text {
                            s: it["s"].as_str().unwrap_or("").to_string(),
                            x: 0.0,
                            y: 0.0,
                            h: 3.0,
                            align: "left",
                            rot: 0.0,
                            bold: false,
                        }),
                        _ => Some(Item::Path { pts: vec![[0.0, 0.0], [1.0, 1.0]], w: 0.2, dash: None, closed: false, fill: false }),
                    })
                    .collect(),
            })
            .collect();
        assert_eq!(needs_font(&lists, r["c"]["title"].as_str().unwrap_or("")), r["v"].as_bool().unwrap_or(false), "{}", r["c"]);
    }
}
