//! plate-read.js (0.17.0): `plateSource`, `tryPlate` and `makeEditable` on an opened file. The JavaScript needs the manifold
//! WebAssembly kernel for `tryPlate`, which this tree does not carry, so these check what the Rust kernel can: a plate saved as an
//! import step is found, read, built into a scratch part, rebuilt by the Rust kernel and measured, and the rebuilt part reads back
//! as the same plate. (The mesh comes from the same JSON the oracle test uses, which the JavaScript produced.)

use cc_part::plate_read_build as pb;
use cc_part::{jv, mesh_import, part};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/plate_read_oracle.json");

fn mesh_of(name: &str) -> (Vec<f64>, Vec<u32>) {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let c = root["cases"].as_array().expect("cases").iter().find(|c| c["op"] == "read" && c["name"] == name).expect("case");
    let pos = c["positions"].as_array().expect("positions").iter().map(|v| v.as_f64().unwrap_or(0.0)).collect();
    let idx = c["indices"].as_array().expect("indices").iter().map(|v| v.as_f64().unwrap_or(0.0) as u32).collect();
    (pos, idx)
}

fn part_with_import(name: &str) -> Value {
    let (pos, idx) = mesh_of(name);
    let mut p = part::new_part("Opened");
    let m = mesh_import::encode_mesh(&pos, &idx, None);
    part::add_feature(&mut p, "import", &json!({ "mesh": m, "units": "mm", "up": "y" })).expect("import step");
    p
}

// The Rust mesh kernel is the 0.5 one: its linear pattern has one direction, so the plate rebuilt here has a bolt circle (which it
// builds); a two-direction grid is read and built into features (the oracle test compares them with the JavaScript) but the 0.5
// kernel would cut only its first row.
#[test]
fn a_plate_is_found_read_rebuilt_and_checked() {
    for (name, t, size, kind) in [("disc_boltcircle", 4.0, [80.0, 80.0], "circle")] {
        let p = part_with_import(name);
        let src = pb::plate_source(&p);
        assert!(matches!(src, pb::Source::Ok { .. }));
        let tried = pb::try_plate(&src);
        let read = tried.read.as_ref().map_err(|e| e.0.clone()).expect("a plate");
        assert!(
            (read.thickness - t).abs() < 1e-6 && (read.size[0] - size[0]).abs() < 1e-6 && (read.size[1] - size[1]).abs() < 1e-6,
            "{name}"
        );
        let check = tried.check.expect("checked");
        assert!(check.ok && check.max < 0.05, "{name}: max {} mean {}", check.max, check.mean);
        assert_eq!(tried.made.as_ref().map(|m| (m.dof, m.conflicts)), Some((0, 0)), "{name}");
        assert_eq!(read.groups.iter().filter(|g| g.group.kind == kind).count(), 1, "{name}");
    }
}

#[test]
fn makeeditable_hides_the_opened_body_and_keeps_the_check() {
    let mut p = part_with_import("disc_boltcircle");
    let pb::Source::Ok { feature_id, .. } = pb::plate_source(&p) else { panic!("source") };
    let t = pb::try_plate(&pb::plate_source(&p));
    let read = t.read.expect("a plate");
    let made = pb::make_editable(&mut p, &feature_id, &read, t.check.as_ref()).expect("made");
    assert!(made.holes.len() == 1 && made.patterns.len() == 1);
    let imp = part::features(&p).iter().find(|f| jv::s(f, "type") == "import").cloned().expect("import");
    assert_eq!(imp["reference"], json!(true));
    assert_eq!(p["bodyInfo"][feature_id.as_str()]["hidden"], json!(true));
    assert!(p["rollback"].is_null() && jv::n(&p, "resolution") >= 256.0);
    let ex = part::features(&p).iter().find(|f| jv::s(f, "type") == "extrude").cloned().expect("extrude");
    assert!(ex["plateCheck"]["max"].is_number());
    // the part now rebuilds as one body
    let r = cc_part::kernel::regenerate(&p, None);
    assert!(
        r.results.values().all(|v| matches!(jv::s(v, "status"), "ok" | "suppressed")),
        "{:?}",
        r.results.values().map(|v| jv::s(v, "status").to_string()).collect::<Vec<_>>()
    );
}

#[test]
fn what_cannot_be_read_is_refused_in_a_word() {
    let empty = part::new_part("None");
    assert!(matches!(pb::plate_source(&empty), pb::Source::Refused { why: "no_import" }));
    let mut two = part_with_import("slotted_rect");
    let (pos, idx) = mesh_of("disc_boltcircle");
    part::add_feature(&mut two, "import", &json!({ "mesh": mesh_import::encode_mesh(&pos, &idx, None), "units": "mm", "up": "y" }))
        .expect("second import");
    assert!(matches!(pb::plate_source(&two), pb::Source::Refused { why: "other_steps" }));
    let mut other = part_with_import("slotted_rect");
    part::add_feature(&mut other, "extrude", &json!({ "depth": 3 })).expect("a step");
    assert!(matches!(pb::plate_source(&other), pb::Source::Refused { why: "other_steps" }));
    let t = pb::try_plate(&pb::plate_source(&empty));
    assert_eq!(t.read.err().map(|e| e.0), Some("no_import".to_string()));
    // a cube is no plate
    let (pos, idx) = mesh_of("cube");
    let mut cube = part::new_part("Cube");
    part::add_feature(&mut cube, "import", &json!({ "mesh": mesh_import::encode_mesh(&pos, &idx, None), "units": "mm", "up": "y" }))
        .expect("import");
    assert_eq!(pb::try_plate(&pb::plate_source(&cube)).read.err().map(|e| e.0), Some("too_thick".to_string()));
}
