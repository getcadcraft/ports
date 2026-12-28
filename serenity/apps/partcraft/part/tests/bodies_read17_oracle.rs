//! The file-reading pieces of bodies.js and fill-surfaces.js (0.17.0) against the JS:
//! `node tests/bodies_read17_oracle.mjs <partcraft-0.17.0>/app > tests/data/bodies_read17_oracle.json`; every case is replayed.

mod common;

use cc_part::bodies_read17 as b;
use cc_part::jv;
use cc_part::readers::Ctx;
use common::compare;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/bodies_read17_oracle.json");

fn und(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undefined"))
}
fn table(t: &[b::WeldNumber]) -> Value {
    Value::Array(t.iter().map(|(k, key, lo, hi)| json!([k, key, jv::num(*lo), jv::num(*hi)])).collect())
}

#[test]
fn body_readers_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    let ids: HashSet<String> = ["f1", "f2", "f3"].iter().map(ToString::to_string).collect();
    let types: HashMap<String, String> =
        [("f1", "sketch"), ("f2", "extrude"), ("f3", "sketch")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let ctx = Ctx { ids: &ids, types: &types, any_id: false };
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let got: Result<Value, String> = match op {
            "readSurfaceRef" => Ok(b::read_surface_ref(und(g.get("r"))).unwrap_or(Value::Null)),
            "readPanelSteps" => b::read_panel_steps(jv::arr(g.get("v"))).map(Value::Array),
            "readSketchTool" => b::read_sketch_tool(&g["r"], &ctx),
            "projUses" => Ok(Value::Bool(b::proj_uses(jv::s(g, "shape"), jv::s(g, "k")))),
            "consts" => Ok(json!({
                "WELD_NUMBERS": table(&b::WELD_NUMBERS), "WELD_STITCH_NUMBERS": table(&b::WELD_STITCH_NUMBERS), "WELD_SPOT_NUMBERS": table(&b::WELD_SPOT_NUMBERS), "WELD_SEAM_NUMBERS": table(&b::WELD_SEAM_NUMBERS),
                "WELD_FLARE_NUMBERS": table(&b::WELD_FLARE_NUMBERS), "WELD_PROJ_NUMBERS": table(&b::WELD_PROJ_NUMBERS), "WELD_PROJ_SHAPES": b::WELD_PROJ_SHAPES, "WELD_STUD_NUMBERS": table(&b::WELD_STUD_NUMBERS),
                "WELD_ALONG_NUMBERS": table(&b::WELD_ALONG_NUMBERS), "WELD_MAX_OFF": b::WELD_MAX_OFF, "WELD_MAX_PICKS": b::WELD_MAX_PICKS, "WELD_MAX_PASSES": b::WELD_MAX_PASSES, "FILL_MAX_SURFACES": b::FILL_MAX_SURFACES,
                "WELD_PLUG_KEYS": b::WELD_PLUG_KEYS, "WELD_STITCH_DEFAULTS": b::weld_stitch_defaults(), "WELD_SPOT_DEFAULTS": b::weld_spot_defaults(), "WELD_SEAM_DEFAULTS": b::weld_seam_defaults(),
                "WELD_FLARE_DEFAULTS": b::weld_flare_defaults(), "WELD_PROJ_DEFAULTS": b::weld_proj_defaults(), "WELD_PLUG_DEFAULTS": b::weld_plug_defaults(), "WELD_PICK_DEFAULTS": b::weld_pick_defaults(),
                "WELD_ALONG_DEFAULTS": b::weld_along_defaults()
            })),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
