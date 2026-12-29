//! plan-tables.js (0.17.0) against the module run under Node, with the real parcels, units, point-groups and point-table modules.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs pt_oracle.mjs > tests/data/plan_tables_oracle.json` (record cleaning on
//! good and hostile records, the column labels, text widths, and 17 tables x feet and metres: their data and layout).
mod oracle_util;
use cc_civil::plan_tables::*;
use cc_civil::point_table::PointTable;
use cc_civil::points::Pt;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/plan_tables_oracle.json")).unwrap_or(Value::Null)
}
fn table(o: &Value) -> PointTable {
    let pts: Vec<Pt> = o["points"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|p| Pt {
            n: p["n"].as_str().unwrap_or("").to_string(),
            x: p["x"].as_f64().unwrap_or(f64::NAN),
            y: p["y"].as_f64().unwrap_or(f64::NAN),
            z: p["z"].as_f64(),
            d: p["d"].as_str().unwrap_or("").to_string(),
            blk: None,
        })
        .collect();
    PointTable::from_points(pts)
}
fn big() -> PointTable {
    PointTable::from_points(
        (0..2300)
            .map(|i| Pt {
                n: (i + 1).to_string(),
                x: f64::from(i),
                y: -f64::from(i),
                z: Some(f64::from(i) / 10.0),
                d: "TREE".into(),
                blk: None,
            })
            .collect(),
    )
}
fn summary(lay: &Value) -> Value {
    let items = lay["items"].as_array().cloned().unwrap_or_default();
    json!({ "w": lay["w"], "h": lay["h"], "box": lay["box"], "n": items.len(), "first": items.first(), "last": items.last() })
}

#[test]
fn constants_labels_widths_and_cleaning_match_the_javascript() {
    let o = oracle();
    let cols: Value = json!({ "parcels": columns("parcels"), "courses": columns("courses"), "points": columns("points") });
    let layers = json!({ "parcels": layer_of("parcels"), "courses": layer_of("courses"), "points": layer_of("points") });
    let shapes_o = json!({ "feature": shapes("feature"), "parcel": shapes("parcel"), "pad": shapes("pad") });
    assert_same(&o["consts"][0], &json!(MAX_ROWS), "MAX_ROWS");
    assert_same(&o["consts"][1], &json!(MAX_TABLES), "MAX_TABLES");
    assert_same(&o["consts"][2], &json!(DEF_ROWS), "DEF_ROWS");
    assert_same(&o["consts"][3], &json!(DEF_MM), "DEF_MM");
    assert_same(&o["consts"][4], &json!(KINDS), "KINDS");
    assert_same(&o["consts"][5], &cols, "COLUMNS");
    assert_same(&o["consts"][6], &layers, "LAYER_OF");
    assert_same(&o["consts"][7], &shapes_o, "SHAPES");
    for l in o["labels"].as_array().cloned().unwrap_or_default() {
        assert_eq!(
            l["l"].as_str().unwrap_or("?"),
            column_label(l["id"].as_str().unwrap_or(""), l["u"].as_str().unwrap_or("")),
            "label {} {}",
            l["id"],
            l["u"]
        );
    }
    for w in o["widths"].as_array().cloned().unwrap_or_default() {
        assert_same(&w["w"], &json!(text_width(w["s"].as_str().unwrap_or(""))), &format!("width of {}", w["s"]));
    }
    for c in o["clean"].as_array().cloned().unwrap_or_default() {
        assert_same(&c["out"], &json!(clean_plan_table(&c["in"])), &format!("clean {}", c["in"]));
    }
    let l = &o["cleanList"];
    assert_same(&l["out"], &json!(clean_plan_tables(Some(&l["in"]))), "list");
    assert_same(&l["notList"], &json!(clean_plan_tables(None)), "no list");
    assert_same(&l["notArr"], &json!(clean_plan_tables(Some(&json!({})))), "not an array");
    let many: Vec<Value> = (0..130).map(|i| json!({ "id": format!("tb{i}"), "kind": "parcels", "x": 10, "y": 20, "mm": 2.5, "cols": ["name"], "source": { "ids": null } })).collect();
    assert_eq!(clean_plan_tables(Some(&json!(many))).len() as u64, l["many"].as_u64().unwrap_or(0), "many");
}

#[test]
fn table_data_and_layout_match_the_javascript() {
    let o = oracle();
    let t = table(&o);
    assert!(o["tables"].as_array().map_or(0, Vec::len) >= 30);
    for row in o["tables"].as_array().cloned().unwrap_or_default() {
        let units = row["units"].as_str().unwrap_or("ft");
        let what = format!("{} {units}", row["name"]);
        let data = table_data(&row["rec"], &o["state"], &t, units);
        assert_same(&row["data"], &data, &format!("data {what}"));
        let lay = layout_plan_table(&row["rec"], &data, if units == "m" { 0.5 } else { 1.0 });
        if row["lay"]["items"].is_array() {
            assert_same(&row["lay"], &lay, &format!("layout {what}"));
        } else {
            assert_same(&row["lay"], &summary(&lay), &format!("layout summary {what}"));
        }
    }
    let wide = &o["wide"];
    let lay = layout_plan_table(
        &json!({ "id": "tb5", "kind": "parcels", "x": 0, "y": 0, "mm": 1, "cols": ["perim"], "source": { "ids": ["r1"] } }),
        &wide["data"],
        2.0,
    );
    assert_same(&wide["lay"], &lay, "wide title");
}

#[test]
fn big_tables_are_cut_at_the_row_limit() {
    let o = oracle();
    let rec = &o["tables"].as_array().and_then(|a| a.iter().find(|r| r["name"] == "pointsAll")).cloned().unwrap_or(Value::Null)["rec"];
    let d = table_data(rec, &o["state"], &big(), "ft");
    let b = &o["big"];
    assert_eq!(d["rows"].as_array().map_or(0, Vec::len) as u64, b["rows"].as_u64().unwrap_or(0));
    assert_same(&b["more"], &d["more"], "more");
    assert_same(&b["note"], &d["note"], "note");
    assert_same(&b["last"], &d["rows"][d["rows"].as_array().map_or(0, Vec::len) - 1], "last row");
    let mut r2 = rec.clone();
    r2["rows"] = json!(500);
    let lay = layout_plan_table(&r2, &d, 1.0);
    assert_same(
        &b["lay"],
        &json!({ "w": lay["w"], "h": lay["h"], "box": lay["box"], "n": lay["items"].as_array().map_or(0, Vec::len) }),
        "big layout",
    );
    let grp = o["tables"].as_array().and_then(|a| a.iter().find(|r| r["name"] == "pointsGroup")).cloned().unwrap_or(Value::Null);
    let g = table_data(&grp["rec"], &o["state"], &big(), "ft");
    assert_same(
        &o["bigGroup"],
        &json!({ "rows": g["rows"].as_array().map_or(0, Vec::len), "more": g["more"], "note": g["note"] }),
        "big group",
    );
}
