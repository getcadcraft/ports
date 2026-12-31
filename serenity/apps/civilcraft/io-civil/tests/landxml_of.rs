//! civil-agent.js `landXmlOf` (0.17.0): the project as LandXML text against the JavaScript.
//! Oracle: `APP=<0.17.0 app folder> node --import ../../../civil/tests/oracle_js_w4_v4/loader.mjs lx_oracle.mjs > ../../../io-civil/tests/data/landxml_of_oracle.json`
//! from `civil/tests/oracle_js_w5_v1` (the loader needs the vendored delaunator and robust-predicates in an `nm/` folder next to it).
use cc_civil::points::Pt;
use cc_civil::project::Project;
use cc_civil::rail::rail_defaults;
use cc_io_civil::landxml_of::land_xml_of;
use serde_json::{Value, json};

fn project(units: &str) -> Project {
    let mut p = Project::new();
    let k = if units == "m" { 1.0 } else { 3.28084 };
    let mut rail = rail_defaults(units);
    rail["on"] = json!(true);
    let (sp, un) = if units == "m" { (120, "km/h") } else { (75, "mph") };
    p.state["units"] = json!(units);
    p.state["name"] = json!("Test & <site>");
    p.state["alignments"] = json!([
        { "id": "a1", "name": "Main line", "pis": [{ "x": 0, "y": 0 }, { "x": 300.0 * k, "y": 0 }, { "x": 500.0 * k, "y": 100.0 * k, "r": 400.0 * k, "cant": 100 }, { "x": 700.0 * k, "y": 300.0 * k }],
          "start": 0, "pvis": [{ "sta": 0, "z": 100 }, { "sta": 760.0 * k, "z": 104 }], "rail": rail, "design": { "speed": sp, "unit": un } },
        { "id": "a2", "name": "Road", "pis": [{ "x": 0, "y": 200.0 * k }, { "x": 400.0 * k, "y": 200.0 * k }], "start": 0, "pvis": [{ "sta": 0, "z": 100 }, { "sta": 400.0 * k, "z": 101 }] },
        { "id": "a3", "name": "Flat", "pis": [{ "x": 0, "y": 400.0 * k }, { "x": 300.0 * k, "y": 400.0 * k }], "start": 0, "pvis": [] },
    ]);
    p.state["features"] = json!([
        { "id": "f1", "name": "Kerb", "pts": [{ "x": 10, "y": 10, "z": 100 }, { "x": 60, "y": 20, "z": 101 }], "closed": false },
        { "id": "f2", "name": "Guide", "pts": [{ "x": 0, "y": 0, "z": 100 }, { "x": 5, "y": 5, "z": 100 }], "closed": false, "construction": true },
    ]);
    p.state["network"] = json!({ "name": "Net", "type": "storm", "rules": {},
        "structures": [{ "id": "s1", "name": "MH1", "x": 30, "y": 100, "rim": 100, "inv": 97, "dia": 1.2 }, { "id": "s2", "name": "MH2", "x": 80, "y": 100, "rim": 100, "inv": 96.5, "dia": 1.2 }],
        "pipes": [{ "id": "p1", "name": "P1", "from": "s1", "to": "s2", "dia": 0.3, "n": 0.013 }] });
    p
}

/// `new Date(2026, 5, 15, 10, 20, 30)` on the local wall clock, as milliseconds.
fn date_ms() -> f64 {
    1_781_518_830_000.0
}

#[test]
fn the_landxml_of_a_project_is_the_javascripts() {
    let o: Value = serde_json::from_str(include_str!("data/landxml_of_oracle.json")).unwrap_or(Value::Null);
    // a TIN read from a file with marked breakline sides
    let mut p = project("m");
    let mut pts = Vec::new();
    let mut faces = Vec::new();
    for j in 0..4 {
        for i in 0..4 {
            pts.push(json!({ "x": 100 + i * 10, "y": 50 + j * 10, "z": 100.0 + f64::from(i) * 0.5 + f64::from(j) * 0.25 }));
        }
    }
    for j in 0..3 {
        for i in 0..3 {
            let a = j * 4 + i;
            faces.push(json!([a, a + 1, a + 5]));
            faces.push(json!([a, a + 5, a + 4]));
        }
    }
    p.state["surface"]["tin"] = json!({ "pts": pts, "faces": faces, "edges": [[0, 5], [5, 10], [3, 7], [2, 99], [1, 1.5]] });
    p.state["surface"]["name"] = json!("Read TIN");
    p.state["network"] = Value::Null;
    p.state["network"] = project("m").state["network"].clone();
    assert_eq!(land_xml_of(&mut p, date_ms()), o["tin"].as_str().unwrap_or(""), "tin");
    // points
    let mut p = project("ft");
    let mut g = Vec::new();
    let mut n = 1usize;
    for x in (0..=40).step_by(10) {
        for y in (0..=30).step_by(10) {
            g.push(Pt {
                n: n.to_string(),
                x: f64::from(x),
                y: f64::from(y),
                z: Some(100.0 + f64::from(x) * 0.01 + f64::from(y) * 0.02),
                d: "G".into(),
                blk: None,
            });
            n += 1;
        }
    }
    p.set_points(g, "ground");
    p.state["surface"]["name"] = json!("");
    assert_eq!(land_xml_of(&mut p, date_ms()), o["points"].as_str().unwrap_or(""), "points");
    // alignments only
    let mut p = project("m");
    p.state["network"] = Value::Null;
    p.state["features"] = json!([]);
    assert_eq!(land_xml_of(&mut p, date_ms()), o["alignments"].as_str().unwrap_or(""), "alignments");
}
