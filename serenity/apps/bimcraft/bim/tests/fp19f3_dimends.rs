// Oracle test for dim_ends (dim-ends.js 0.17.0): cleanEnds, the drawing choice in force, endShape. Expected values come from the JavaScript
// (node tests/fp19f3_dimends_oracle.mjs tests/data/fp19f3_dimends_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::dim_ends::{Active, clean_ends, end_shape};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f3_dimends_oracle.json");

fn arg(v: &J) -> Option<J> {
    if v.get("$undef").is_some() { None } else { Some(v.clone()) }
}
fn p2(v: &J) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)]
}

#[test]
fn fp19f3_dim_ends_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        match c["fn"].as_str().unwrap_or("") {
            "cleanEnds" => {
                let e = arg(&c["e"]);
                let g = clean_ends(e.as_ref());
                let got = json!({ "kind": g.kind, "size": g.size });
                if let Err(m) = fp19f_common::same(&got, &c["out"], &format!("cleanEnds#{i}")) {
                    bad.push(m);
                }
            }
            _ => {
                let d = arg(&c["d"]);
                let mut a = Active::default();
                a.set_drawing(d.as_ref());
                let mut items: Vec<J> = c["in"].as_array().cloned().unwrap_or_default();
                a.apply_dashes(&mut items);
                let ends = a.ends();
                let dash: Vec<J> =
                    ["hidden", "center", "zero", "x"].iter().map(|k| json!([a.dash_for(k, &json!(9)), a.has_dash(k)])).collect();
                let got = json!({ "ends": { "kind": ends.kind, "size": ends.size }, "dash": dash, "items": items });
                let want = json!({ "ends": c["ends"], "dash": c["dash"], "items": c["items"] });
                if let Err(m) = fp19f_common::same(&got, &want, &format!("drawing#{i}")) {
                    bad.push(m);
                }
            }
        }
    }
    for (i, e) in doc["ends"].as_array().expect("ends").iter().enumerate() {
        let into = e["into"].as_f64().unwrap_or(1.0);
        let unit = e["unit"].as_f64().unwrap_or(1.0);
        let s = end_shape(
            e["kind"].as_str().unwrap_or(""),
            e["size"].as_f64().unwrap_or(0.0),
            p2(&e["q"]),
            p2(&e["u"]),
            p2(&e["n"]),
            into,
            unit,
        );
        let got = json!({ "lines": s.lines, "fills": s.fills });
        if let Err(m) = fp19f_common::same(&got, &e["out"], &format!("endShape#{i}")) {
            bad.push(m);
        }
    }
    assert!(bad.is_empty(), "{} differ, first: {:?}", bad.len(), &bad[..bad.len().min(4)]);
}
