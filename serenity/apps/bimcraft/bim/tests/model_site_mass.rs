//! model-site-mass.js 0.17.0 (draw/model_site_mass.rs): readMasses (footprints from the extruded profile, from a pset's bodies and from a freeform
//! cage; counter-clockwise; the storeys of the building), insidePoint and cageFootprint against the JavaScript. Expected values come from the JavaScript in
//! data/model_site_mass_oracle.json:
//!   node tests/model_site_mass_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
mod common_e;
use cc_bim::draw::mass_cage::read_cage;
use cc_bim::draw::model_site_mass as ms;
use cc_bim::draw::writer::W;
use cc_bim::wapi::P;
use common_e::{close, f, load, open};
use serde_json::{Value as J, json};

fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1])]).collect()
}
fn pj(p: &P) -> J {
    match p {
        P::Undef | P::Null => J::Null,
        P::Bool(b) => json!(b),
        P::Num(n) => json!(n),
        P::Str(s) => json!(s.lossy()),
        _ => J::Null,
    }
}

#[test]
fn site_masses_match_the_javascript() {
    let d = load("model_site_mass_oracle.json");
    let mut api = open(d["model"].as_str().unwrap().to_string());
    let mut w = W::new(&mut api).unwrap();
    let got: Vec<J> = ms::read_masses(&mut w)
        .unwrap()
        .iter()
        .map(|m| {
            json!({ "guid": m.guid, "name": m.name, "massId": m.mass_id, "use": m.use_, "floors": m.floors, "floorHeight": m.floor_height, "footprint": m.footprint, "gfa": m.gfa,
                "base": m.base, "parcel": m.parcel, "storeys": m.storeys.len(), "hasBuilding": m.building.is_some(), "pts": m.pts,
                "solid": m.solid.as_ref().map_or(J::Null, |s| J::Array(s.iter().map(|b| json!({ "pts": b.pts, "z0": b.z0, "h": b.h })).collect())),
                "hasCage": m.cage.is_some(), "neighbor": m.neighbor, "roofKind": m.roof_kind, "pitch": m.pitch,
                "attrs": m.attrs.as_ref().map_or(J::Null, |a| J::Object(a.iter().map(|(k, v)| (k.clone(), pj(v))).collect())),
                "height": m.height, "heightFrom": m.height_from, "source": m.source, "key": m.key })
        })
        .collect();
    close(&J::Array(got), &d["masses"], "readMasses");
    for (k, p) in d["polys"].as_object().unwrap() {
        close(&json!(ms::inside_point(&pts(p))), &d["inside"][k], &format!("insidePoint {k}"));
    }
    for (k, c) in d["cages"].as_object().unwrap() {
        let cage = read_cage(c).unwrap();
        close(&json!(ms::cage_footprint(&cage).unwrap()), &d["foot"][k], &format!("cageFootprint {k}"));
    }
}
