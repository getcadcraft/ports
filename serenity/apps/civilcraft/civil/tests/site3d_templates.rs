//! site3d-templates.js (0.17.0) `drapeOf`, `templateMesh` and `layerColor` against the module run under Node
//! (tests/oracle_js_w4_v3/tp_oracle.mjs): terrain templates on a ground (clockwise and off-the-edge shapes, holes and a skip rule, a shape
//! outside the ground, a tiny one), the grid fallback over `maxPts`, and the label calls.
mod oracle_mesh;
mod oracle_util;
use cc_civil::geo::{P2, P3};
use cc_civil::site3d_landscape::{Builder, Owner};
use cc_civil::site3d_templates::{Layer, TplIn, drape_of, layer_color, template_mesh};
use cc_civil::tin::Surface;
use oracle_mesh::{mesh_summary, sum_of};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn poly(v: &Value) -> Vec<P2> {
    v.as_array()
        .map(|a| a.iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN) }).collect())
        .unwrap_or_default()
}
fn flat(p: &[P3]) -> Vec<f64> {
    p.iter().flat_map(|q| [q.x, q.y, q.z]).collect()
}

#[test]
fn templates_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_templates_oracle.json")).expect("oracle json");
    let s = &o["surf"];
    let surf = Surface::new(
        nums(&s["X"]),
        nums(&s["Y"]),
        nums(&s["Z"]),
        nums(&s["tris"]).iter().map(|x| *x as u32).collect(),
        s["ox"].as_f64().unwrap_or(0.0),
        s["oy"].as_f64().unwrap_or(0.0),
    );
    let org =
        [o["origin"]["x"].as_f64().unwrap_or(0.0), o["origin"]["y"].as_f64().unwrap_or(0.0), o["origin"]["z"].as_f64().unwrap_or(0.0)];
    let exag = o["exag"].as_f64().unwrap_or(1.0);
    let l = move |x: f64, y: f64, z: f64| [x - org[0], y - org[1], (z - org[2]) * exag];
    let sb = nums(&o["skipBox"]);
    let skip_box = move |x: f64, y: f64| x >= sb[0] && x <= sb[2] && y >= sb[1] && y <= sb[3];
    let list = o["list"].as_array().expect("list");
    for (k, t) in list.iter().enumerate() {
        let holes: Vec<Vec<P2>> = t["holes"].as_array().map(|h| h.iter().map(poly).collect()).unwrap_or_default();
        let has_skip = t.get("skipBox").is_some();
        let d = drape_of(&surf, &poly(&t["shape"]), 20000, &holes, if has_skip { Some(&skip_box) } else { None });
        let got = d.map(|d| {
            json!({
                "pts": sum_of(&flat(&d.pts)), "tris": sum_of(&d.tris.iter().map(|x| *x as f64).collect::<Vec<_>>()),
                "ring": d.ring.iter().map(|r| sum_of(&flat(r))).collect::<Vec<_>>(),
            })
        });
        assert_same(&o["drapes"][k], &got.unwrap_or(Value::Null), &format!("drape {k}"));
    }
    let sq = poly(&json!([{"x":510,"y":710},{"x":600,"y":710},{"x":600,"y":800},{"x":510,"y":800}]));
    let small = drape_of(&surf, &sq, 10, &[], None).map(|d| json!({ "pts": sum_of(&flat(&d.pts)), "tris": sum_of(&d.tris.iter().map(|x| *x as f64).collect::<Vec<_>>()), "ring": d.ring.len() }));
    assert_same(&o["small"], &small.unwrap_or(Value::Null), "small");

    let ins: Vec<TplIn> = list
        .iter()
        .map(|t| TplIn {
            name: t.get("name").cloned(),
            shape: poly(&t["shape"]),
            holes: t["holes"].as_array().map(|h| h.iter().map(poly).collect()).unwrap_or_default(),
            skip: if t.get("skipBox").is_some() { Some(&skip_box) } else { None },
            surf: &surf,
            layers: t["layers"].as_array().map(|a| a.iter().map(Layer::read).collect()).unwrap_or_default(),
            owner: Owner {
                kind: t["owner"]["kind"].as_str().unwrap_or("").into(),
                id: t["owner"].get("id").cloned(),
                name: t["owner"].get("name").cloned(),
            },
        })
        .collect();
    let mut b = Builder::new();
    let mut labels: Vec<Value> = Vec::new();
    let n = {
        let mut cb = |k: &str, text: &str, x: f64, y: f64, z: f64, c: &str| labels.push(json!([k, text, x, y, z, c]));
        template_mesh(&mut b, &ins, &l, Some(&mut cb))
    };
    assert_eq!(n as f64, o["n"].as_f64().unwrap_or(-1.0));
    assert_same(&o["mesh"], &mesh_summary(&b.done("k", "n")), "mesh");
    assert_same(&o["labels"], &Value::Array(labels), "labels");
    let mut b2 = Builder::new();
    assert_eq!(template_mesh(&mut b2, &ins, &l, None) as f64, o["n2"].as_f64().unwrap_or(-1.0));
    assert_same(&o["mesh2"], &mesh_summary(&b2.done("k", "n")), "mesh without labels");

    let ls: Vec<Layer> = o["list"][0]["layers"].as_array().expect("layers").iter().map(Layer::read).collect();
    let got: Vec<String> = vec![
        layer_color(ls.first(), 0),
        layer_color(ls.get(1), 1),
        layer_color(ls.get(2), 2),
        layer_color(ls.get(3), 3),
        layer_color(None, 4),
        layer_color(Some(&Layer::read(&json!({}))), 7),
    ];
    assert_same(&o["colors"], &json!(got), "layerColor");
}
