//! landscape/planting.js (0.17.0): bed and hedge fill, the kept spacing, shares, the file reader and the geometry helpers, against
//! the module run under Node:
//!   node pp_oracle.mjs > tests/data/landscape_planting_oracle.json
//! (a species sample of the seed list, some rows altered; pseudo-random beds and hedges from a fixed seed; the file reader on
//! hand-made and random files. The Rust file reader takes the cleaners of grading, planted areas, freeform, sections and
//! worksheets as parameters; the files here have none of those lists, so each gives what the JS gives.)

mod oracle_util;
use cc_civil::js;
use cc_civil::landscape_planting as lp;
use lp::{Cleaners, FillPt, Index};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/landscape_planting_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn index(o: &Value) -> Index {
    let sp = list(&o["in"]["species"]);
    lp::species_index(&sp[..20.min(sp.len())], &list(&o["in"]["palette"]))
}
fn pt_value(p: &FillPt) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("x".into(), json!(p.x));
    m.insert("y".into(), json!(p.y));
    if let Some(k) = &p.key {
        m.insert("key".into(), json!(k));
    }
    if let Some(i) = p.mi {
        m.insert("mi".into(), json!(i));
    }
    Value::Object(m)
}
fn summary(pts: &[FillPt]) -> Value {
    let mut h: u32 = 0x811c_9dc5;
    for q in pts {
        let s = format!(
            "{}|{}|{}|{}",
            q.key.clone().unwrap_or("undefined".into()),
            q.mi.map_or("undefined".into(), |i| i.to_string()),
            js::round(q.x * 1e6),
            js::round(q.y * 1e6)
        );
        for b in s.bytes() {
            h ^= u32::from(b);
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    json!({
        "n": pts.len(), "first": pts.first().map_or(Value::Null, pt_value), "last": pts.last().map_or(Value::Null, pt_value),
        "sum": pts.iter().fold(0.0, |s, q| s + q.x * 1.7 + q.y * 0.3), "hash": h,
        "all": if pts.len() <= 40 { json!(pts.iter().map(pt_value).collect::<Vec<_>>()) } else { Value::Null },
    })
}
fn merged(mut a: Value, b: Value) -> Value {
    if let (Some(x), Some(y)) = (a.as_object_mut(), b.as_object()) {
        x.extend(y.clone());
    }
    a
}
fn bed(f: &lp::BedFill) -> Value {
    let v = f.to_value();
    merged(
        summary(&f.pts),
        json!({ "counts": v["counts"], "mixCounts": v["mixCounts"], "spacing": f.spacing, "area": f.area, "capped": f.capped }),
    )
}
fn hedge(f: &lp::HedgeFill) -> Value {
    merged(summary(&f.pts), json!({ "length": f.length, "spacing": f.spacing, "capped": f.capped }))
}

#[test]
fn fills() {
    let o = oracle();
    let idx = index(&o);
    let mut keys: Vec<&String> = idx.keys().collect();
    keys.sort();
    let mut want: Vec<String> = list(&o["index"]["keys"]).iter().filter_map(|k| k.as_str().map(str::to_string)).collect();
    want.sort();
    assert_eq!(keys.into_iter().cloned().collect::<Vec<_>>(), want);
    assert_eq!(idx["my-own"]["key"], o["index"]["own"]);
    let beds = list(&o["in"]["beds"]);
    let rows: Vec<Value> = beds.iter().map(|b| bed(&lp::bed_fill(b, &idx, "m", None))).collect();
    assert_same(&o["bedFill"], &json!(rows), "bedFill");
    let rows: Vec<Value> = beds.iter().map(|b| bed(&lp::bed_fill(b, &idx, "ft", None))).collect();
    assert_same(&o["bedFillUnits"], &json!(rows), "bedFill ft");
    let keep = |x: f64, y: f64, s: f64| x + y * 0.5 > 3.0 && s != -1.0;
    let rows: Vec<Value> = beds.iter().map(|b| bed(&lp::bed_fill(b, &idx, "m", Some(&keep)))).collect();
    assert_same(&o["bedFillKeep"], &json!(rows), "bedFill keep");
    let hedges = list(&o["in"]["hedges"]);
    let rows: Vec<Value> = hedges.iter().map(|h| hedge(&lp::hedge_fill(h, &idx, "m"))).collect();
    assert_same(&o["hedgeFill"], &json!(rows), "hedgeFill");
    let rows: Vec<Value> = hedges.iter().map(|h| hedge(&lp::hedge_fill(h, &idx, "ft"))).collect();
    assert_same(&o["hedgeFillUnits"], &json!(rows), "hedgeFill ft");
    assert!(o["bedFill"].as_array().is_some_and(|a| a.iter().any(|r| r["capped"] == json!(true))));
}

#[test]
fn spacing_and_shares() {
    let o = oracle();
    let idx = index(&o);
    let kept = list(&o["in"]["kept"]);
    assert_same(&o["sig"], &json!(kept.iter().map(|k| lp::spacing_sig(k)).collect::<Vec<_>>()), "spacingSig");
    let ls: Vec<Value> = kept
        .iter()
        .map(|k| json!([lp::list_spacing_m(k, &idx, 2), lp::list_spacing_m(k, &idx, 1), lp::list_spacing_m(k, &idx, 2)]))
        .collect();
    // the JS call with no edition is the current list (2); with 1 it is the first edition's
    let want = list(&o["listSpacing"]);
    let got: Vec<Value> = ls.iter().map(|r| json!([r[0], r[1], r[2]])).collect();
    assert_same(&json!(want), &json!(got), "listSpacingM");
    assert_same(&o["used"], &json!(kept.iter().map(|k| lp::used_spacing_m(k, &idx)).collect::<Vec<_>>()), "usedSpacingM");
    let beds: Vec<Value> = list(&o["in"]["beds"]);
    assert_same(&o["bedSpacing"], &json!(beds.iter().map(|b| lp::bed_spacing_m(b, &idx)).collect::<Vec<_>>()), "bedSpacingM");
    assert_same(&o["stale"], &json!(kept.iter().map(|k| lp::spacing_stale(k, &idx)).collect::<Vec<_>>()), "spacingStale");
    let dropped: Vec<Value> = kept
        .iter()
        .take(20)
        .map(|k| {
            let mut c = k.clone();
            lp::drop_spacing(&mut c);
            c
        })
        .collect();
    assert_same(&o["dropped"], &json!(dropped), "dropSpacing");
    let l = &o["in"]["ls"];
    assert_same(&o["freeze"], &lp::freeze_spacing(l, Some(&idx)), "freezeSpacing");
    assert_same(&o["freezeNoIndex"], &lp::freeze_spacing(l, None), "freezeSpacing no index");
    let mut small = Index::new();
    let idx_all = index(&o);
    let key0 = o["index"]["keys"][0].as_str().unwrap_or("");
    small.insert(key0.to_string(), idx_all[key0].clone());
    assert_same(&o["freezeSmall"], &lp::freeze_spacing(l, Some(&small)), "freezeSpacing small index");
    assert_same(&o["freezeNull"][0], &lp::freeze_spacing(&Value::Null, Some(&idx)), "freezeSpacing null");
    let cases = list(&o["in"]["shares"]);
    let got: Vec<Value> = cases
        .iter()
        .map(|c| {
            json!(lp::shares(
                &list(&c["mix"]).iter().map(|m| m["pct"].as_f64().unwrap_or(0.0)).collect::<Vec<_>>(),
                c["n"].as_f64().unwrap_or(0.0)
            ))
        })
        .collect();
    assert_same(&o["shares"], &json!(got), "shares");
    let w: Value = json!(lp::supply_words().into_iter().fold(serde_json::Map::new(), |mut m, (k, v)| {
        m.insert(k, json!(v));
        m
    }));
    assert_same(&o["supplyWords"], &w, "supplyWords");
    assert_same(&o["unitM"], &json!([lp::unit_m("m"), lp::unit_m("ft"), lp::unit_m("us-ft")]), "unitM");
    assert_same(&o["empty"], &lp::empty_landscape(), "emptyLandscape");
    let c = &o["consts"];
    assert_eq!(
        (c["MAX_PLANTS"].as_u64(), c["MAX_BEDS"].as_u64(), c["MAX_FILL"].as_u64(), c["MAX_SYMBOLS"].as_u64(), c["PLANT_LIST"].as_i64()),
        (
            Some(lp::MAX_PLANTS as u64),
            Some(lp::MAX_BEDS as u64),
            Some(lp::MAX_FILL as u64),
            Some(lp::MAX_SYMBOLS as u64),
            Some(lp::PLANT_LIST)
        )
    );
    assert_eq!(c["LIST_CHANGES"]["1"]["populus-nigra"].as_f64(), lp::list_change(1, "populus-nigra"));
}

#[test]
fn geometry_and_file_reader() {
    let o = oracle();
    let cases = list(&o["in"]["insideCases"]);
    let pts = |c: &Value| -> Vec<cc_civil::geo::P2> {
        list(&c["pts"]).iter().map(|p| cc_civil::geo::P2 { x: p["x"].as_f64().unwrap_or(0.0), y: p["y"].as_f64().unwrap_or(0.0) }).collect()
    };
    let xy = |c: &Value| (c["x"].as_f64().unwrap_or(0.0), c["y"].as_f64().unwrap_or(0.0));
    assert_same(&o["inside"], &json!(cases.iter().map(|c| lp::inside(xy(c).0, xy(c).1, &pts(c))).collect::<Vec<_>>()), "inside");
    assert_same(
        &o["edgeDist"],
        &json!(
            cases
                .iter()
                .map(|c| json!([lp::edge_dist(xy(c).0, xy(c).1, &pts(c), true), lp::edge_dist(xy(c).0, xy(c).1, &pts(c), false)]))
                .collect::<Vec<_>>()
        ),
        "edgeDist",
    );
    let z = cc_civil::geo::P2 { x: 0.0, y: 0.0 };
    assert_same(
        &o["edgeDistDegenerate"],
        &json!([lp::edge_dist(1.0, 1.0, &[z, z], true), lp::edge_dist(1.0, 1.0, &[z], false), lp::edge_dist(1.0, 1.0, &[], true)]),
        "edgeDist degenerate",
    );
    let pal = |rows: &[Value]| -> Vec<Value> { rows.iter().map(|r| merged(r.clone(), json!({ "cleaned": true }))).collect() };
    let grading = |_: Option<&Value>, _: &str| json!([]);
    let other = |_: &Value| json!([]);
    let other2 = |_: &Value, _: &str| json!([]);
    let ws = |_: &Value| None;
    let with = Cleaners { palette: Some(&pal), grading: &grading, freeform: &other, areas: &other2, sections: &other2, worksheet: &ws };
    let without = Cleaners { palette: None, grading: &grading, freeform: &other, areas: &other2, sections: &other2, worksheet: &ws };
    let files = list(&o["in"]["files"]);
    assert_same(
        &o["cleanLandscape"],
        &json!(files.iter().map(|f| lp::clean_landscape(Some(f), "m", &with)).collect::<Vec<_>>()),
        "cleanLandscape",
    );
    assert_same(
        &o["cleanLandscapeNoPalette"],
        &json!(files.iter().map(|f| lp::clean_landscape(Some(f), "ft", &without)).collect::<Vec<_>>()),
        "cleanLandscape no palette",
    );
    let assets: Vec<Value> =
        files.iter().map(|f| f.get("assets").filter(|a| a.is_object() || a.is_array()).map_or(Value::Null, lp::clean_assets)).collect();
    assert_same(&o["cleanAssets"], &json!(assets), "cleanAssets");
}
