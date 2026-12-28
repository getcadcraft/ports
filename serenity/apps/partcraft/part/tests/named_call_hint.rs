//! The `namedFaces` call a rebuild records (`Out::last_named`, what the replay of the app's own diff tool re-runs) now
//! carries the `triHint` it was given: one entry per triangle (a flat face's surface number, -1 on no surface, -2 not
//! known), none when the body was not made from a mesh. A body made from a tool mesh (a converted sheet) has one, a plain
//! extrusion has none. The hint decides `triFace`, which the install oracle (`sheet_b3_install_oracle.rs`) compares with
//! the JS through the face lists.

use cc_part::{jv, kernel};
use serde_json::Value;

#[test]
fn the_recorded_call_has_the_hint() {
    let raw = std::fs::read_to_string(format!("{}/tests/fixtures/sheet_b3_parts.json", env!("CARGO_MANIFEST_DIR"))).expect("fixture");
    let fixture: Value = serde_json::from_str(&raw).expect("fixture json");
    let (mut with, mut without) = (0usize, 0usize);
    for c in jv::arr(fixture.get("cases")) {
        let name = jv::s(c, "name");
        let Some(p) = c.get("part") else { continue };
        let r = kernel::regenerate(p, None);
        let Some(call) = r.last_named.as_ref() else { continue };
        let ntri = call.indices.len() / 3;
        match &call.tri_hint {
            Some(h) => {
                assert_eq!(h.len(), ntri, "{name}: one hint per triangle");
                assert!(h.iter().all(|&x| x >= -2), "{name}: hints are -2, -1 or a surface number");
                with += 1;
            }
            None => without += 1,
        }
    }
    assert!(with > 0, "some part has hints");
    assert!(without > 0, "some part has none");
}
