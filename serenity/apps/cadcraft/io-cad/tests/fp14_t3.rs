//! The 0.14.0 forward-port, slice T3: what named selection sets and saved Quick select filters keep in a DXF or DWG
//! file (`selsets-file.js`). Which objects are in a set rides on the objects as extended data (`CADCRAFT_SELSET`);
//! the set names and the filters ride an unused block `CADCRAFT_SELECTION` of POINTs carrying one JSON text in
//! pieces (`CCSEL:<n>:<piece>`).
//!
//! `tests/data/fp14-selsets-app.dxf` was written by CadCraft 0.14.0's own `writeDxf` (run under node) from a drawing
//! of four lines and a circle with the sets and filters the first test names.

use cc_cad::Doc;
use cc_cad::selsets;
use cc_io_cad::dwg_save::{DWG_VERSIONS, SaveOpts, save_dwg};
use serde_json::{Value, json};

fn load(input: &Value) -> Doc {
    let mut d = Doc::new();
    d.load(input);
    d
}
fn opts(v: &str) -> SaveOpts {
    SaveOpts { version: v.into(), created_ms: Some(1_791_720_000_000.0), guid_sequence: true, ..SaveOpts::default() }
}
/// saveDwg → readDwg → importDwg: the doc.load input of the file read back.
fn dwg_round(d: &Doc, v: &str) -> Value {
    let s = save_dwg(d, &opts(v)).expect("saves");
    let tag = String::from_utf8_lossy(&s.bytes[..6]).into_owned();
    let m = cc_io_dwg::read_dwg(&s.bytes, &cc_io_dwg::ReadOpts::default());
    cc_io_cad::import_dwg(&m, &tag).expect("reads back")
}
/// The sets by name with how many members each has, and the filters as (name, inside the selection, exclude).
type Kept = (Vec<(String, usize)>, Vec<(String, bool, bool)>);

fn kept(d: &Doc) -> Kept {
    (
        selsets::list_sets(d).into_iter().map(|s| (s.name, s.ids.len())).collect(),
        selsets::list_filters(d).into_iter().map(|f| (f.name, f.apply_sel, f.exclude)).collect(),
    )
}
/// The members of a set as the kind of object each is (ids are given anew when a file is read).
fn members(d: &Doc, name: &str) -> Vec<String> {
    let ids = selsets::find_set(d, name).map(|s| s.ids).unwrap_or_default();
    let mut kinds: Vec<String> = ids.iter().filter_map(|id| d.get(*id)).map(|e| e.typ().to_string()).collect();
    kinds.sort();
    kinds
}

/// The drawing the reference's file was written from: sets Walls (two lines and the circle), "Dörr 2" (two lines)
/// and Empty (no member left), filters "Long lines" and "Notes text" (308 characters of value).
fn drawing() -> Doc {
    let mut ents: Vec<Value> = (0..4).map(|i| json!({"type": "line", "layer": "0", "x1": 0, "y1": i, "x2": 10, "y2": i})).collect();
    ents.push(json!({"type": "circle", "layer": "0", "cx": 5, "cy": 5, "r": 2}));
    let mut d = load(&json!({"layers": [{"name": "0"}], "entities": ents}));
    d.change("seed", |d| {
        selsets::save_set(d, "Walls", &[1, 2, 5])?;
        selsets::save_set(d, "Dörr  2", &[2, 3])?;
        selsets::save_set(d, "Empty", &[4])?;
        selsets::remove_from_set(d, "Empty", &[4])?;
        selsets::save_filter(d, &json!({"name": "Long lines", "type": "line", "prop": "length", "op": ">", "value": 5}))?;
        let value = format!("note  {} é", "x".repeat(300));
        let notes =
            json!({"name": "Notes text", "apply": "sel", "type": "text", "prop": "contents", "op": "*", "value": value, "exclude": true});
        selsets::save_filter(d, &notes)?;
        Ok(())
    })
    .expect("seeded");
    d
}
fn expected() -> Kept {
    (
        vec![("Walls".into(), 3), ("Dörr 2".into(), 2), ("Empty".into(), 0)],
        vec![("Long lines".into(), false, false), ("Notes text".into(), true, true)],
    )
}
fn check(d: &Doc, label: &str) {
    assert_eq!(kept(d), expected(), "{label}");
    assert_eq!(members(d, "Walls"), ["circle", "line", "line"], "{label}");
    assert_eq!(members(d, "Dörr 2"), ["line", "line"], "{label}");
    let notes = selsets::find_filter(d, "notes text").expect("the filter");
    assert_eq!(
        notes.value,
        selsets::FilterValue::Str(format!("note  {} é", "x".repeat(300))),
        "{label}: the value, its two spaces and its accent"
    );
    assert_eq!(selsets::find_filter(d, "Long lines").map(|f| f.value), Some(selsets::FilterValue::Num(5.0)), "{label}");
    assert_eq!(d.meta.get(selsets::DATA_KEY), None, "{label}: the reader's record does not stay in meta");
}

/// Sets, their members, a set with no member left and the saved filters come back from DXF R12, DXF 2000 and every
/// DWG version this crate writes.
#[test]
fn selection_sets_and_saved_filters_travel_in_dxf_r12_r2000_and_dwg() {
    let d = drawing();
    check(&d, "as made");
    for (label, text) in [
        ("R12", cc_io_cad::dxf_write::write_dxf(&d).expect("R12 saves").0),
        ("2000", cc_io_cad::dxf2000::write_dxf2000(&d).expect("2000 saves").0),
    ] {
        assert!(text.contains("CADCRAFT_SELECTION"), "{label}: the block was not written");
        assert!(text.contains("CCSEL:0:"), "{label}: the payload was not written");
        assert!(text.contains("CADCRAFT_SELSET"), "{label}: the members' extended data was not written");
        let back = load(&cc_io_cad::dxf_read::read_dxf(&text).expect("reads back"));
        check(&back, label);
        assert!(
            !back.blocks.keys().any(|n| n.eq_ignore_ascii_case("CADCRAFT_SELECTION")),
            "{label}: the block is not a block of the drawing"
        );
    }
    for (key, _) in DWG_VERSIONS {
        let back = load(&dwg_round(&d, key));
        check(&back, &format!("DWG {key}"));
    }
    // a drawing with neither has no block
    let plain = load(&json!({"layers": [{"name": "0"}], "entities": [{"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 0}]}));
    let text = cc_io_cad::dxf_write::write_dxf(&plain).expect("R12 saves").0;
    assert!(!text.contains("CADCRAFT_SELECTION") && !text.contains("CCSEL:"), "an empty drawing grew the block");
}

/// The file CadCraft 0.14.0 itself wrote from the same drawing is read the same: its four pieces ride one POINT.
#[test]
fn a_file_the_app_wrote_is_read() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/fp14-selsets-app.dxf");
    let text = std::fs::read_to_string(p).expect("the fixture");
    assert_eq!(text.matches("CCSEL:").count(), 4);
    let d = load(&cc_io_cad::dxf_read::read_dxf(&text).expect("reads"));
    check(&d, "the app's file");
}

/// A block that is not this format's is passed over: the drawing keeps what its objects say and nothing else.
#[test]
fn a_block_that_is_not_the_formats_is_passed_over() {
    let d = drawing();
    let text = cc_io_cad::dxf_write::write_dxf(&d).expect("R12 saves").0;
    let wrong = text.replace("cadcraft-selection", "cadcraft-something");
    assert_ne!(wrong, text);
    let back = load(&cc_io_cad::dxf_read::read_dxf(&wrong).expect("reads back"));
    let (sets, filters) = kept(&back);
    assert_eq!(
        sets,
        [("Walls".to_string(), 3), ("Dörr 2".to_string(), 2)],
        "the sets the objects carry; the empty one was only in the list"
    );
    assert!(filters.is_empty());
}
