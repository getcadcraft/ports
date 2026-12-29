//! site3d-corridor-body.js (0.17.0) `corridorBodyMesh` and `isGravel` against the module run under Node, written into a mesh builder and
//! through the clip builder (tests/oracle_js_w4_v3/cb_oracle.mjs). Large arrays are compared as count, sum, weighted sum, first and last values.
mod oracle_mesh;
mod oracle_util;
use cc_civil::site3d_clip::ClipBuilder;
use cc_civil::site3d_corridor_body::{BodyOpts, CorridorIn, corridor_body_mesh, is_gravel};
use cc_civil::site3d_landscape::{Builder, Palette};
use oracle_util::assert_same;
use serde_json::Value;

#[test]
fn corridor_body_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_corridor_body_oracle.json")).expect("oracle json");
    let org =
        [o["origin"]["x"].as_f64().unwrap_or(0.0), o["origin"]["y"].as_f64().unwrap_or(0.0), o["origin"]["z"].as_f64().unwrap_or(0.0)];
    let exag = o["exag"].as_f64().unwrap_or(1.0);
    let l = move |x: f64, y: f64, z: f64| [x - org[0], y - org[1], (z - org[2]) * exag];
    let g = &o["ground"];
    let (z0, sx, sy, xmax) = (
        g["z0"].as_f64().unwrap_or(0.0),
        g["sx"].as_f64().unwrap_or(0.0),
        g["sy"].as_f64().unwrap_or(0.0),
        g["xmax"].as_f64().unwrap_or(0.0),
    );
    let ground = move |x: f64, y: f64| if x > xmax { None } else { Some(z0 + sx * x + sy * y) };
    let colors = o["compColors"].clone();
    let comp_color = move |c: &cc_civil::site3d_corridor_body::Comp| {
        c.kind.as_deref().and_then(|k| colors.get(k)).and_then(Value::as_str).map(str::to_string)
    };
    let mut pal = Palette::new();
    for (k, v) in o["palette"].as_object().expect("palette") {
        pal = pal.with(k, v.as_str().unwrap_or(""));
    }
    let list = o["corridors"].as_array().expect("corridors");
    let cors: Vec<CorridorIn> = list
        .iter()
        .map(|c| CorridorIn {
            id: c.get("id").cloned(),
            name: c.get("name").cloned(),
            sections: c["sections"].as_array().map_or(&[][..], Vec::as_slice),
            corner_fill: c.get("cornerFill").and_then(Value::as_array).map_or(&[][..], Vec::as_slice),
        })
        .collect();
    for c in o["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("");
        let opts = BodyOpts {
            k: c["k"].as_f64().unwrap_or(1.0),
            comp_color: Some(&comp_color),
            ground_at: if c["withGround"] == true { Some(&ground) } else { None },
        };
        let mut base = Builder::new();
        let n = if c["clip"].is_null() {
            corridor_body_mesh(&mut base, &cors, &l, &pal, &opts)
        } else {
            let rings: Vec<Vec<[f64; 2]>> = c["clip"]
                .as_array()
                .expect("clip")
                .iter()
                .map(|r| r.as_array().expect("ring").iter().map(|p| [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)]).collect())
                .collect();
            let mut cb = ClipBuilder::new(&mut base, &rings);
            corridor_body_mesh(&mut cb, &cors, &l, &pal, &opts)
        };
        assert_eq!(n as f64, c["n"].as_f64().unwrap_or(-1.0), "{name}: triangle count");
        assert_same(&c["out"], &oracle_mesh::mesh_summary(&base.done("k", "n")), name);
    }
    for q in o["gravel"].as_array().expect("gravel") {
        assert_eq!(is_gravel(q[0].get("material"), q[0].get("name")), q[1].as_bool().unwrap_or(false), "isGravel {}", q[0]);
    }
}
