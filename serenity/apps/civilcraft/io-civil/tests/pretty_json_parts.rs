//! ifc-native.js `prettyJsonParts(project, obj)` (0.17.0): the project file written with its points row by row. Oracle:
//! `civil/tests/oracle_js_w5_v3/pj_oracle.mjs` (no points, awkward ones, more than one block of 4096 rows); the text is checked by length,
//! `hash64` and its first and last characters.
use cc_civil::ifc_native::hash64;
use cc_civil::points::Pt;
use cc_civil::point_table::PointTable;
use cc_io_civil::ifc_native_io::pretty_json_parts;
use serde_json::Value;

fn pt(r: &Value) -> Pt {
    Pt {
        n: r["n"].as_str().unwrap_or("").to_string(),
        x: r["x"].as_f64().unwrap_or(0.0),
        y: r["y"].as_f64().unwrap_or(0.0),
        z: r["z"].as_f64(),
        d: r["d"].as_str().unwrap_or("").to_string(),
        blk: r.get("blk").cloned(),
    }
}

#[test]
fn the_parts_text_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/pretty_json_parts_oracle.json")).unwrap_or(Value::Null);
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 3);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let pts: Vec<Pt> = c["points"].as_array().map(|a| a.iter().map(pt).collect()).unwrap_or_default();
        let table = PointTable::from_points(pts);
        let t = pretty_json_parts(&table, &c["obj"]).unwrap_or_default();
        assert_eq!(t.encode_utf16().count() as u64, c["len"].as_u64().unwrap_or(0), "{name}: length");
        let units: Vec<u16> = t.encode_utf16().collect();
        let head = String::from_utf16_lossy(units.get(..400.min(units.len())).unwrap_or(&[]));
        assert_eq!(head, c["head"].as_str().unwrap_or(""), "{name}: head");
        assert!(t.ends_with(c["tail"].as_str().unwrap_or("?")), "{name}: tail");
        assert_eq!(hash64(&t), c["hash"].as_str().unwrap_or(""), "{name}: hash64");
    }
}
