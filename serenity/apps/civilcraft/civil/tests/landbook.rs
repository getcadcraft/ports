//! landbook.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node lb_oracle.mjs > tests/data/landbook_oracle.json
//! (device fixes, new and cleaned walks with dropped points, places, records with duplicate ids and parcels, proposals with
//! curved lots, rules, settings, applicant, fields, IFC models, the sheet, the place pack, ids kept unique and `seq` moved
//! past the highest id, the empty-book test). The file holds the inputs the script used.

mod oracle_util;
use cc_civil::landbook as lb;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/landbook_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn walks_and_fixes() {
    let o = oracle();
    let fixes: Vec<Value> = list(&o["in"]["fixes"]).iter().map(|f| lb::clean_fix(f).unwrap_or(Value::Null)).collect();
    assert_same(&o["fix"], &Value::Array(fixes), "fix");
    let nw = json!([
        lb::new_walk(None, 0.0, None),
        lb::new_walk(Some(&json!("  Field\u{1} walk ")), 5.0, Some(&json!("x".repeat(100)))),
        lb::new_walk(Some(&json!(7)), -1.0, Some(&Value::Null)),
        lb::new_walk(None, f64::NAN, None),
    ]);
    assert_same(&o["new"], &nw, "new walk");
    let walks: Vec<Value> = list(&o["in"]["walks"]).iter().map(lb::clean_walk).collect();
    assert_same(&o["walk"], &Value::Array(walks), "walk");
    let places: Vec<Value> = list(&o["in"]["places"]).iter().map(|p| lb::clean_place(p).unwrap_or(Value::Null)).collect();
    let want_places = json!([Value::Null, Value::Null, Value::Null, {"first": {"lat": -90, "lon": 180}, "anchor": {"x": -5, "y": 6}}]);
    assert_same(&want_places, &Value::Array(places), "places");
}

#[test]
fn books() {
    let o = oracle();
    let books: Vec<Value> = list(&o["in"]["books"]).iter().map(lb::clean_book).collect();
    assert_same(&o["book"], &Value::Array(books), "book");
    let eb = list(&o["in"]["emptyBooks"]);
    let book = &o["in"]["books"][0];
    let mut no_settings = lb::empty_book();
    if let Some(m) = no_settings.as_object_mut() {
        m.remove("settings");
    }
    let got = json!([
        lb::empty_book(),
        lb::book_empty(&lb::empty_book()),
        lb::book_empty(&Value::Null),
        lb::book_empty(&Value::Null),
        lb::book_empty(&lb::clean_book(&json!({"v": 1}))),
        lb::book_empty(&lb::clean_book(book)),
        lb::book_empty(&eb[0]),
        lb::book_empty(&eb[1]),
        lb::book_empty(&no_settings),
        lb::book_empty(&eb[2]),
    ]);
    assert_same(&o["empty"], &got, "empty book");
    let c = &o["consts"];
    assert_eq!(c[0], json!(lb::WALK_FORMAT));
    assert_same(&c[1], &json!(lb::WALK_VERSION), "walk version");
    assert_same(
        &c[2],
        &json!({"points": lb::LIMITS_POINTS, "track": lb::LIMITS_TRACK, "fixes": lb::LIMITS_FIXES, "name": lb::LIMITS_NAME, "code": lb::LIMITS_CODE, "maxAcc": lb::LIMITS_MAX_ACC}),
        "limits",
    );
    assert_same(&c[3], &json!(lb::BOOK_VERSION), "book version");
    assert_same(
        &c[4],
        &json!({"m2": lb::area_unit("m2"), "ha": lb::area_unit("ha"), "ft2": lb::area_unit("ft2"), "ac": lb::area_unit("ac")}),
        "area units",
    );
    assert_eq!(c[5], json!(lb::STATUSES));
    assert_eq!(c[6], json!(lb::KINDS));
    assert_same(
        &c[7],
        &json!({"records": lb::MAX_RECORDS, "walks": lb::MAX_WALKS, "proposals": lb::MAX_PROPOSALS, "rules": lb::MAX_RULES, "children": lb::MAX_CHILDREN, "ring": lb::MAX_RING, "models": lb::MAX_MODELS, "modelBuildings": lb::MAX_MODEL_BUILDINGS}),
        "max",
    );
    assert_same(&c[8], &lb::default_settings(), "default settings");
    let ring = &o["in"]["ring"];
    assert_same(&o["ring"], &json!([lb::ring_of(None), lb::ring_of(Some(&ring[1]))]), "ring");
    assert_same(
        &o["rec"],
        &json!([
            lb::clean_record(&Value::Null, "a").unwrap_or(Value::Null),
            lb::clean_record(
                &json!({"ref": "R", "recordArea": 5, "areaUnit": "ac", "status": "agreed", "parcel": "r1", "by": "lp1"}),
                "lr9"
            )
            .unwrap_or(Value::Null)
        ]),
        "record",
    );
}
