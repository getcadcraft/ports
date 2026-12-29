//! element-scene.js (0.17.0) against the module run under Node.
//! Oracle: `node --import <stub for delaunator and robust-predicates> scratch/es_oracle.mjs > tests/data/element_scene_oracle.json`
//! (a drawing's styles for linear features, points, ownership, surfaces, pads, terrains, template points and components; plan items
//! of every kind; the looks of the profile, section and 3D views; hostile keys and missing styles included).
mod oracle_util;
use cc_civil::element_scene::*;
use cc_civil::element_styles::styles_of;
use oracle_util::assert_same;
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/element_scene_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn opt_s(v: &Value) -> Option<&str> {
    v.as_str()
}

#[test]
fn styles_applied_to_the_plan_scene_match_the_javascript() {
    let o = oracle();
    let styles = styles_of(Some(&o["state"]));
    for c in list(&o["scenes"]) {
        let mut scene = json!({ "layers": o["layers"], "items": o["itemsIn"] });
        if c["noopt"].as_bool().unwrap_or(false) {
            scene = json!({ "layers": o["layers"], "items": [{ "layer": "N", "kind": "poly", "pts": [] }] });
        }
        apply_element_styles(&mut scene, &styles, c["mm"].as_f64().unwrap_or(1.0));
        assert_same(&c["scene"], &scene, &format!("applyElementStyles mm={}", c["mm"]));
    }
    for t in list(&o["tags"]) {
        let mut items: Vec<Value> = list(&json!([
            "C-TOPO-MAJR",
            "C-TOPO-MINR",
            "C-TOPO-TEXT",
            "C-TOPO-TINN",
            "C-TOPO-BNDY",
            "C-TOPO-SLOP",
            "C-TOPO-BRKL",
            "V-NODE",
            "V-NODE-TEXT",
            "OTHER",
            "toString",
            "constructor"
        ]))
        .iter()
        .map(|l| json!({ "layer": l }))
        .collect();
        items[0]["st"] = json!({ "type": "x", "name": "y" });
        let es = if t["es"].is_null() { json!({}) } else { t["es"].clone() };
        tag_surface(&mut items, &es, t["existing"].as_bool().unwrap_or(false));
        assert_same(&t["items"], &Value::Array(items), &format!("tagSurface {}", t["es"]));
    }
    for (m, want) in list(&o["dxf"]).iter().map(|r| (r[0].as_f64().unwrap_or(1.0), r[1].clone())) {
        assert_same(&want, &Value::Array(dxf_linetypes(m)), "dxfLinetypes");
    }
}

#[test]
fn codes_looks_and_strokes_match_the_javascript() {
    let o = oracle();
    let styles = styles_of(Some(&o["state"]));
    let tpls = [
        o["state"]["templates"].clone(),
        json!([]),
        Value::Null,
        json!([{ "points": [{ "code": "A", "es": "x" }] }, { "points": [{ "code": "B", "existing": true }, { "code": "C", "es": 0 }] }]),
        json!([{}]),
    ];
    for (i, t) in tpls.iter().enumerate() {
        let got = code_styles(Some(t)).map_or(Value::Null, Value::Object);
        assert_same(&o["codes"][i], &got, &format!("codeStyles {i}"));
    }
    let codes = code_styles(o["state"].get("templates"));
    for r in list(&o["lk"]) {
        assert_same(&r[1], &line_style(codes.as_ref(), r[0].as_str().unwrap_or("")).unwrap_or(Value::Null), &format!("lineStyle {}", r[0]));
    }
    assert!(line_style(None, "FL").is_none() && o["lkn"].is_null());
    for r in list(&o["looks"]) {
        let got = look_of(&styles, r[0].as_str().unwrap_or(""), opt_s(&r[1]), r[2].as_bool().unwrap_or(false), r[3].as_str().unwrap_or(""));
        assert_same(&r[4], &got.unwrap_or(Value::Null), &format!("lookOf {} {}", r[0], r[1]));
    }
    for r in list(&o["strokes"]) {
        let dash: Option<Vec<f64>> = r[3].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect());
        let (c, w, d) =
            stroke_of(if r[0].is_null() { None } else { Some(&r[0]) }, r[1].as_str().unwrap_or(""), r[2].as_f64().unwrap_or(0.0), dash);
        assert_same(&r[4], &json!([c, w, d]), &format!("strokeOf {}", r[0]));
    }
    assert!((PX_MM - 96.0 / 25.4).abs() < 1e-12);
}

#[test]
fn the_profile_section_and_3d_looks_match_the_javascript() {
    let o = oracle();
    let styles = styles_of(Some(&o["state"]));
    for r in list(&o["profiles"]) {
        assert_same(&r[1], &profile_looks(&o["state"], &styles, &r[0]), &format!("profileLooks {}", r[0]));
    }
    let styles0 = styles_of(Some(&json!({})));
    let _ = styles0;
    let sl = section_looks(&o["state"], &styles);
    assert_same(&o["section"]["ground"], &sl.ground, "sectionLooks ground");
    assert_same(&o["section"]["design"], &sl.design, "sectionLooks design");
    assert_same(&o["section"]["comps"], &Value::Object(sl.comps.clone()), "sectionLooks comps");
    for r in list(&o["section"]["marks"]) {
        assert_same(&r[1], &sl.mark(r[0].as_str().unwrap_or("")), &format!("mark {}", r[0]));
    }
    let sl0 = section_looks(&json!({}), &styles);
    assert_same(&o["section0"]["ground"], &sl0.ground, "section0 ground");
    assert_same(&o["section0"]["comps"], &Value::Object(sl0.comps.clone()), "section0 comps");
    assert_same(&o["section0"]["mark"], &sl0.mark("FL"), "section0 mark");

    let bl = body_looks_3d(&o["state"], &styles);
    for r in list(&o["body"]["comp"]) {
        assert_same(&r[1], &bl.component(&r[0]).map_or(Value::Null, Value::String), &format!("component {}", r[0]));
    }
    for r in list(&o["body"]["wall"]) {
        assert_same(&r[1], &bl.wall(&r[0]).map_or(Value::Null, Value::String), &format!("wall {}", r[0]));
    }

    let to_line = |v: &Value| -> Line3D {
        let mut rest: Map<String, Value> = v.as_object().cloned().unwrap_or_default();
        for k in ["key", "color", "positions", "segCode", "owners", "segOwner"] {
            rest.remove(k);
        }
        Line3D {
            key: v["key"].as_str().unwrap_or("").to_string(),
            color: v["color"].as_str().map(str::to_string),
            positions: list(&v["positions"]).iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect(),
            seg_code: v
                .get("segCode")
                .filter(|c| c.is_array())
                .map(|c| list(c).iter().map(|s| s.as_str().unwrap_or("").to_string()).collect()),
            owners: v.get("owners").filter(|c| c.is_array()).map(list),
            seg_owner: v.get("segOwner").filter(|c| c.is_array()).map(|c| list(c).iter().map(|s| s.as_u64().unwrap_or(0) as u32).collect()),
            rest,
        }
    };
    let from_line = |l: &Line3D| -> Value {
        let mut m = l.rest.clone();
        m.insert("key".into(), json!(l.key));
        if let Some(c) = &l.color {
            m.insert("color".into(), json!(c));
        }
        m.insert("positions".into(), json!(l.positions.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()));
        if let Some(c) = &l.seg_code {
            m.insert("segCode".into(), json!(c));
        }
        if let Some(c) = &l.owners {
            m.insert("owners".into(), json!(c));
        }
        if let Some(c) = &l.seg_owner {
            m.insert("segOwner".into(), json!(c));
        }
        Value::Object(m)
    };
    for c in list(&o["l3"]) {
        let st = styles_of(Some(&c["state"]));
        let lines: Vec<Line3D> = list(&c["in"]).iter().map(to_line).collect();
        let got: Vec<Value> = style_lines_3d(&lines, &c["state"], &st).iter().map(from_line).collect();
        assert_same(&c["out"], &Value::Array(got), &format!("styleLines3D {}", c["name"]));
    }
}
