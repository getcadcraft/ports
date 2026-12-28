//! nest-sheet.js against the JS run under node. Oracle data: tests/data/nest_sheet_oracle.json, made with
//! `node --import ./reg.mjs o_sheet.mjs nest_sheet_oracle.json` (o_sheet.mjs imports app/nest-sheet.js of DetailCraft 0.17.0: seeded
//! plates of four materials and five thicknesses on 3000 x 1500, 2500 x 1250 and 1000 x 500 sheets with kerf 0 and 3 and trim 0 to 20,
//! zero sizes and counts, a plate too big, one that fits only turned, 1500 of one blank, and the default sheet; every expected value is
//! what the JS returned). `plate_sheet_rows_table` is checked for its shape against the same layouts.

mod common;
use cc_detail::nest::{PlateRow, plate_sheet_rows_table};
use cc_detail::nest_sheet::{SheetPlate, nest_sheets};
use common::{arr, deq, n};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/nest_sheet_oracle.json")).unwrap_or(Value::Null)
}
fn plates(v: &Value) -> Vec<SheetPlate> {
    arr(v)
        .iter()
        .map(|p| SheetPlate {
            mark: p["mark"].as_str().unwrap_or("").to_string(),
            thickness: n(&p["thickness"]),
            material: p["material"].as_str().unwrap_or("").to_string(),
            w: n(&p["w"]),
            h: n(&p["h"]),
            count: n(&p["count"]),
        })
        .collect()
}
fn j(r: &cc_detail::nest_sheet::Sheets) -> Value {
    json!({
        "sheets": r.sheets.iter().map(|s| json!({
            "thickness": s.thickness, "material": s.material, "w": s.w, "h": s.h, "used": s.used,
            "items": s.items.iter().map(|p| json!({ "mark": p.mark, "x": p.x, "y": p.y, "w": p.w, "h": p.h, "turned": p.turned })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "tooBig": r.too_big, "pieces": r.pieces,
    })
}

#[test]
fn sheets() {
    let o = oracle();
    let mut turned = 0;
    for r in arr(&o["runs"]) {
        let s = arr(&r["sheet"]);
        let got = nest_sheets(&plates(&r["plates"]), [n(&s[0]), n(&s[1])], n(&r["kerf"]), n(&r["trim"]));
        turned += got.sheets.iter().flat_map(|s| s.items.iter()).filter(|p| p.turned).count();
        deq(&j(&got), &r["r"], &format!("{} {} {}", r["sheet"], r["kerf"], r["trim"]));
    }
    assert!(turned >= 3, "{turned}");
    let d = nest_sheets(&plates(&json!([])), [3000.0, 1500.0], 3.0, 0.0);
    assert!(d.sheets.is_empty());
}

#[test]
fn table() {
    let o = oracle();
    for r in arr(&o["tables"]) {
        let pl = plates(&r["plates"]);
        let rows: Vec<PlateRow> = pl
            .iter()
            .map(|p| PlateRow {
                mark: p.mark.clone(),
                count: p.count,
                t: Some(p.thickness),
                b: Some(p.h),
                material: p.material.clone(),
                length: p.w,
                outline: None,
                weight: 0.0,
            })
            .collect();
        let s = arr(&r["sheet"]);
        let (t, too_big, count) = plate_sheet_rows_table(&rows, [n(&s[0]), n(&s[1])], n(&r["kerf"]), n(&r["trim"]));
        // the Rust catalog may word a "nest.sheet.*" key the JS run (no catalog) gave back as it is: those cells are only checked to be there
        let want = &r["r"];
        assert_eq!(t.len(), arr(&want["table"]).len());
        for (g, w) in t.iter().zip(arr(&want["table"])) {
            for (a, b) in g.iter().zip(arr(&w)) {
                let b = b.as_str().unwrap_or("");
                if b.starts_with("nest.") || b.contains(" nest.sheet.turned") {
                    assert!(!a.is_empty());
                } else {
                    assert_eq!(a, b);
                }
            }
        }
        assert_eq!(json!(too_big), want["tooBig"]);
        assert_eq!(json!(count), want["count"]);
    }
}
