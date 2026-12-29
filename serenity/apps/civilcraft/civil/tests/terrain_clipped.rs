//! terrain-objects.js `clippedPart` (0.17.0) against the module run under Node (the private function reached through a copy of the module
//! whose imports are made absolute; real delaunator 5.1.0 and robust-predicates 3.0.3 from the project's vendor folder).
//! Oracle: `node --import <loader for the two vendored packages> scratch/tc_oracle.mjs > tests/data/terrain_clipped_oracle.json`
//! (a plain patch, one with an inner hole, several pieces, cut-out holes that leave nothing, no ground, too few corners; the summary of
//! each build: its surface's figures and heights, the outline, the counts and the parts). A message that comes from the surface builder
//! is a catalog key under Node and a sentence here: it is compared as "a message".
mod oracle_util;
use cc_civil::geo::P3;
use cc_civil::grading::Patch;
use cc_civil::i18n::F;
use cc_civil::terrain_clipped::clipped_part;
use cc_civil::terrain_objects::TerrainShape;
use cc_civil::tin::Breakline;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn p3(v: &Value) -> P3 {
    P3 { x: v["x"].as_f64().unwrap_or(f64::NAN), y: v["y"].as_f64().unwrap_or(f64::NAN), z: v["z"].as_f64().unwrap_or(f64::NAN) }
}
fn ring(v: &Value) -> Vec<P3> {
    list(v).iter().map(p3).collect()
}
fn patch(v: &Value) -> Patch {
    Patch {
        problems: list(&v["problems"]).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect(),
        region: v.get("region").filter(|r| r.is_array()).map(ring),
        points: ring(&v["points"]),
        breaklines: list(&v["breaklines"])
            .iter()
            .map(|b| Breakline {
                name: b["name"].as_str().unwrap_or("").to_string(),
                pts: ring(&b["pts"]),
                from_group: false,
                terrain_support: false,
            })
            .collect(),
        more: list(&v["more"]).iter().map(patch).collect(),
        clip_rings: v.get("rings").filter(|r| r.is_array()).map(|r| list(r).iter().map(ring).collect()),
        ..Patch::default()
    }
}
fn words(k: &str, _: &[(&str, F)]) -> String {
    k.to_string()
}
fn msg(v: &Value) -> Value {
    json!(
        list(v)
            .iter()
            .map(|s| if s.as_str().is_some_and(|x| x.starts_with("tn.")) { s.clone() } else { json!("<message>") })
            .collect::<Vec<_>>()
    )
}
fn summary(b: &TerrainShape) -> Value {
    let s = b.surface.as_ref().map(|s| {
        let st = s.stats();
        let (pts, faces) = s.to_faces();
        let z: Vec<Value> = [(5.0, 5.0), (25.0, 25.0), (45.0, 45.0), (95.0, 95.0), (-5.0, -5.0), (20.0, 70.0), (50.0, 20.0)].iter().map(|(x, y)| s.elevation_at(*x, *y, 1e-6).map_or(Value::Null, |v| json!(v))).collect();
        json!({ "st": { "points": st.points, "triangles": st.triangles, "minZ": st.min_z, "maxZ": st.max_z, "area2d": st.area2d, "area3d": st.area3d }, "faces": faces.len(), "pts": pts.len(), "z": z })
    });
    let ring_j = |r: &[P3]| json!(r.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect::<Vec<_>>());
    json!({
        "surface": s, "problems": msg(&json!(b.problems)), "notes": msg(&json!(b.notes)),
        "outer": b.outer.as_ref().map(|o| ring_j(o)), "holes": b.holes.iter().map(|h| ring_j(h)).collect::<Vec<_>>(), "stats": b.stats,
        "counts": { "features": b.counts_features, "points": b.counts_points }, "data": { "breaklines": b.data_breaklines, "points": b.data_points },
        "object": b.object, "clipped": b.clipped, "parts": b.parts.iter().map(summary).collect::<Vec<_>>(),
    })
}

#[test]
fn clipped_parts_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/terrain_clipped_oracle.json")).unwrap_or(Value::Null);
    let cases = list(&o["cases"]);
    assert!(cases.len() >= 9);
    for c in &cases {
        let got = summary(&clipped_part(&c["obj"], &patch(&c["pt"]), &words));
        let mut want = c["res"].clone();
        fn norm(v: &mut Value) {
            for k in ["problems", "notes"] {
                v[k] = msg(&v[k]);
            }
            if let Some(p) = v["parts"].as_array_mut() {
                p.iter_mut().for_each(norm);
            }
        }
        norm(&mut want);
        assert_same(&want, &got, &format!("clippedPart {}", c["name"]));
    }
}
