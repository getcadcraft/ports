//! `cc_detail::rc::sheets::placed_sheet` against `placedSheet` of app/rc/sheets.js of DetailCraft 0.17.0 under Node (MW.1514): the drawing of a lapped placed
//! bar for each of the lapped records of the rc_handbars oracle (53 of them, on A3, A1 and A4, under the two sets of settings of that test), every item of the
//! sheet compared to 1e-9. The laps come from `handbars::placed_laps`, the groups from `handbars::placed_groups`. The words come through a stand-in `w(key,
//! vars)` = `key{name=value,…}`; a text is 0.55 h a letter wide, 0.6 h in bold. Oracle:
//! `DC_APP=<DetailCraft 0.17.0 app folder> node --import ./reg.mjs o_placed.mjs rc_placed_sheet_017_oracle.json data/rc_handbars_oracle.json`.

mod common;
use cc_detail::rc::handbars as hb;
use cc_detail::rc::sheets::{Bar, Opts, Paper, PlacedItem, placed_sheet};
use cc_detail::rc_detail::bar_of as sheet_bar;
use common::deq;
use serde_json::{Value, json};

fn hb_bar(n: &str) -> Option<cc_detail::rebar::Bar> {
    cc_detail::rebar::bar(n).cloned()
}
fn paper(name: &str) -> Paper {
    match name {
        "A3" => Paper { w: 420.0, h: 297.0, key: "A3".into(), k: 1.0 },
        "A1" => Paper { w: 841.0, h: 594.0, key: "A1".into(), k: 2.0 },
        _ => Paper { w: 297.0, h: 210.0, key: "A4".into(), k: 0.7 },
    }
}
fn words(key: &str, vars: &[(&str, String)]) -> String {
    if vars.is_empty() {
        key.to_string()
    } else {
        format!("{key}{{{}}}", vars.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(","))
    }
}
fn width(s: &str, h: f64, bold: bool) -> f64 {
    s.encode_utf16().count() as f64 * h * if bold { 0.6 } else { 0.55 }
}
fn bar(n: &str) -> Option<Bar> {
    let b = sheet_bar(n);
    if b.is_null() {
        return None;
    }
    Some(Bar { db: b["db"].as_f64().unwrap_or(f64::NAN), area: b["area"].as_f64().unwrap_or(f64::NAN) })
}
fn bar_label(n: &str) -> String {
    format!("#{n}")
}
fn shape_code(s: &str) -> String {
    format!("SC-{s}")
}
fn dims(_shape: &str, d: &Value) -> [Option<f64>; 3] {
    [d["A"].as_f64(), d["B"].as_f64(), d["C"].as_f64()]
}

#[test]
fn placed_sheets_as_the_js_draws_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/rc_placed_sheet_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 53);
    let settings = [
        json!({ "code": "aci", "fc": 28, "fy": 420, "stock": 12000, "lapClass": "B" }),
        json!({ "code": "ec2", "fc": 30, "fy": 500, "stock": 6000, "lapArc": 15 }),
    ];
    let (mut items, mut radii, mut sides) = (0, 0, 0);
    for c in &all {
        let name = format!("{} p{} s{} {}", c["k"], c["pi"], c["si"], c["paper"]);
        let s = &settings[c["si"].as_u64().unwrap_or(0) as usize];
        let rec = &c["r"];
        let groups = hb::placed_groups(std::slice::from_ref(rec), &hb_bar, Some(s));
        let bars = hb::placed_laps(rec, &hb_bar, s).expect("laps");
        let marks: Vec<(usize, String)> = c["marks"]
            .as_array()
            .map(|a| a.iter().map(|m| (m["group"].as_u64().unwrap_or(0) as usize, m["mark"].as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        let notes: Vec<String> =
            c["notes"].as_array().map(|a| a.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let first = marks.first().map(|m| m.1.trim_end_matches(|ch: char| ch.is_ascii_lowercase()).to_string()).unwrap_or_default();
        let item = PlacedItem { name: first, bars: &bars, groups: &groups, marks, n: 2.0, total: 4.0, notes };
        let o = Opts {
            paper: paper(c["paper"].as_str().unwrap_or("A3")),
            text_width: &width,
            w: &words,
            model: "Tower".into(),
            ref_: "R-7".into(),
            date: "2026-12-29".into(),
            bar: &bar,
            bar_label: &bar_label,
            shape_code: &shape_code,
            schedule_dims: &dims,
            code_name: "ACI 318".into(),
            codes_name: "ACI".into(),
            first: 0.0,
            total: None,
            sub: None,
            label: None,
            fittings: Vec::new(),
            lap_arc: s.get("lapArc").and_then(Value::as_f64),
        };
        let got = placed_sheet(&item, &o);
        deq(&got, &c["sheet"], &name);
        items += got["items"].as_array().map_or(0, Vec::len);
        radii += got["dims"].as_array().map_or(0, Vec::len);
        sides += usize::from(bars.first().is_some_and(|b| b.plan.draw == "side"));
    }
    assert!(items > 1500 && radii >= 10 && sides > 0, "{items} {radii} {sides}");
}
