//! `read_part` on whole part files against the JS `readPart` (tests/oracle_js/read_part_files_dump.mjs). The dump is large (30 MB for
//! the 21 files of the 0.17.0 package), so it is not committed: the test does nothing unless PART_FILES_JSON names one.

mod common;
use cc_part::part;
use common::close;
use serde_json::Value;

#[test]
fn whole_part_files_read_as_the_js_reads_them() {
    let Ok(path) = std::env::var("PART_FILES_JSON") else { return };
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("read the dump")).expect("json");
    let mut bad = Vec::new();
    for c in v.as_array().expect("array") {
        let name = c["file"].as_str().unwrap_or("");
        match (c.get("ok"), part::read_part(&c["raw"])) {
            (Some(w), Ok(g)) => close(w, &g, name, &mut bad),
            (Some(_), Err(e)) => bad.push(format!("{name}: Rust error {e}")),
            (None, Ok(_)) => bad.push(format!("{name}: JS error {} but Rust ok", c["err"])),
            (None, Err(e)) => {
                // the JS ran without a catalog and answers the key; the Rust answers its words
                let want = c["err"].as_str().unwrap_or("");
                let is_key = !want.contains(' ') && want.contains('.');
                if e != want && !(is_key && !e.is_empty()) {
                    bad.push(format!("{name}: error {e} != {}", c["err"]));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(40)]);
}
