//! vectorfx.rs, clip_geom.rs and fx_cad.rs (lib/vectorfx blend.js and clipmask.js, clip-geom.js, fx-cad.js; CadCraft 0.17.0) against
//! the JavaScript. `tests/data/vectorfx_oracle.json`: `node vfx_oracle.mjs` runs the modules on hostile and ordinary inputs (mode
//! spellings, damaged extended-data rows, nested masks, loops, every shape type, drawings loaded in the app's own Doc;
//! `Math.random` replaced by a fixed sequence for newMaskId). Expected values are what the JavaScript returned.
mod h3common;
use cc_cad::{Doc, Entity};
use cc_cad_geom::clip_geom::*;
use cc_cad_geom::fx_cad::*;
use cc_cad_geom::vectorfx::*;
use h3common::{fl, same};
use serde_json::{Value, json};

fn ent(v: &Value) -> Entity {
    Entity::from_value(v)
}
fn mode(v: &Value) -> Value {
    if v["undef"] == json!(true) { Value::Null } else { v["v"].clone() }
}
fn opt(s: Option<String>) -> Value {
    s.map_or(Value::Null, Value::String)
}
fn clip_json(c: &Clip) -> Value {
    json!({"id": c.id, "role": if c.shape { "S" } else { "M" }, "show": c.show})
}
fn xd_entity(none: bool, xd: &Value) -> Entity {
    let mut e = json!({"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1});
    if !none {
        e["xd"] = xd.clone();
    }
    ent(&e)
}

#[test]
fn blend_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/vectorfx_oracle.json")).unwrap();
    for c in d["blend"].as_array().unwrap() {
        if c.get("mode").is_some() {
            let m = mode(&c["mode"]);
            assert_eq!(opt(clean_mode(&m)), c["clean"], "cleanMode {m}");
            assert_eq!(json!(pdf_name(&m)), c["pdf"], "pdfName {m}");
            assert_eq!(json!(css_name(&m)), c["css"], "cssName {m}");
            assert_eq!(json!(canvas_op(&m)), c["canvas"], "canvasOp {m}");
        } else if c.get("xdSet").is_some() {
            let e = xd_entity(c["none"].as_bool().unwrap(), &c["xdSet"]);
            assert_eq!(opt(blend_of(&e)), c["blendOf"], "blendOf {c}");
        } else {
            let a: Vec<Value> = c["eff"].as_array().unwrap().iter().map(mode).collect();
            assert_eq!(opt(effective(&a[0], &a[1], &a[2])), c["out"], "effective {c}");
        }
    }
    for c in d["withBlend"].as_array().unwrap() {
        let e = xd_entity(c["none"].as_bool().unwrap(), &c["xd"]);
        same(&with_blend(&e, &c["mode"]).to_value(), &c["out"], &format!("withBlend {c}"));
    }
}

#[test]
fn clipmask_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/vectorfx_oracle.json")).unwrap();
    for c in d["clips"].as_array().unwrap() {
        let rows = if c["none"] == json!(true) { json!({}) } else { json!({"CADCRAFT_CLIP": c["rows"]}) };
        let e = xd_entity(c["none"].as_bool().unwrap(), &rows);
        let got: Vec<Value> = clips_of(&e).iter().map(clip_json).collect();
        same(&Value::Array(got), &c["out"], &format!("clipsOf {}", c["rows"]));
    }
    let base = ent(&json!({"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1, "xd": {"KEEP": [[1000, "k"]]}}));
    let plain = ent(&json!({"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1}));
    let ws = d["withClips"].as_array().unwrap();
    for c in &ws[..5] {
        let list: Vec<Clip> = c["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| Clip { id: x["id"].as_str().unwrap().into(), shape: x["role"] == "S", show: x["show"].as_bool().unwrap() })
            .collect();
        same(&with_clips(&base, &list).to_value(), &c["out"], "withClips");
        same(&with_clips(&plain, &list).to_value(), &c["plain"], "withClips plain");
    }
    let l = &ws[5];
    let s1 = set_clip(&set_clip(&base, "A", false, false), "B", true, true);
    same(&s1.to_value(), &l["setClip"], "setClip");
    same(&set_clip(&s1, "A", true, true).to_value(), &l["then"], "setClip again");
    same(&drop_clip(&s1, "A").to_value(), &l["drop"], "dropClip");
    same(&drop_clip(&set_clip(&plain, "A", false, false), "A").to_value(), &l["dropAll"], "dropClip all");
    // newMaskId with Math.random replaced by a fixed sequence (a Lehmer generator seeded 7)
    let ids = &d["ids"];
    let mut seed: u64 = 7;
    let mut rnd = move || {
        seed = (seed * 48271) % 2_147_483_647;
        seed as f64 / 2_147_483_647.0
    };
    let got = [new_mask_id(&[], &mut rnd), new_mask_id(&[], &mut rnd), new_mask_id(&["CMxxxxxxx".to_string()], &mut rnd)];
    assert_eq!(json!(got), ids["ids"]);
    assert_eq!(json!(new_mask_id(&[], &mut rnd)), ids["first"]);
    let mut seed: u64 = 7;
    let mut rnd = move || {
        seed = (seed * 48271) % 2_147_483_647;
        seed as f64 / 2_147_483_647.0
    };
    assert_eq!(json!(new_mask_id(&[], &mut rnd)), ids["second"]);
    let mut seed: u64 = 7;
    let mut rnd = move || {
        seed = (seed * 48271) % 2_147_483_647;
        seed as f64 / 2_147_483_647.0
    };
    let taken: Vec<String> = ids["taken"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    assert_eq!(json!(new_mask_id(&taken, &mut rnd)), ids["taken2"]);

    for p in d["plans"].as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        let ents: Vec<Entity> = p["list"].as_array().unwrap().iter().map(ent).collect();
        let list: Vec<&Entity> = ents.iter().collect();
        let plan = plan_masks(&list);
        if p["masks"].is_null() {
            assert!(plan.is_none(), "{name}: plan");
            continue;
        }
        let plan = plan.unwrap_or_else(|| panic!("{name}: a plan"));
        let masks: Vec<Value> = plan
            .masks
            .iter()
            .map(|m| json!({"id": m.id, "shapes": m.shapes, "members": m.members, "show": m.show, "depth": m.depth, "parent": m.parent, "first": m.first}))
            .collect();
        assert_eq!(Value::Array(masks), p["masks"], "{name}: masks");
        let ids = |v: Vec<&Mask>| -> Vec<String> { v.iter().map(|m| m.id.clone()).collect() };
        let n = ents.len();
        assert_eq!(json!((0..n).map(|i| ids(plan.chain(i))).collect::<Vec<_>>()), p["chain"], "{name}: chain");
        assert_eq!(json!((0..n).map(|i| ids(plan.shape_of(i))).collect::<Vec<_>>()), p["shapeOf"], "{name}: shapeOf");
        assert_eq!(json!((0..n).map(|i| plan.level(i).map(|m| m.id.clone())).collect::<Vec<_>>()), p["level"], "{name}: level");
        assert_eq!(json!((0..n).map(|i| plan.is_shape(i)).collect::<Vec<_>>()), p["isShape"], "{name}: isShape");
        let loops: Vec<Value> = plan
            .masks
            .iter()
            .map(|m| {
                let shapes: Vec<&Entity> = m.shapes.iter().map(|i| list[*i]).collect();
                json!(clip_loops_of(&shapes))
            })
            .collect();
        same(&Value::Array(loops), &p["clipLoops"], &format!("{name}: clipLoops"));
    }
    let lp = &d["loops"][0];
    let per: Vec<Vec<Vec<f64>>> = lp["per"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o.as_array().unwrap().iter().filter(|l| !l.is_null()).map(|l| l.as_array().unwrap().iter().map(fl).collect()).collect())
        .collect();
    let nl = normalize_loops(&per);
    same(&json!(nl), &lp["norm"], "normalizeLoops");
    for p in lp["points"].as_array().unwrap() {
        assert_eq!(json!(point_in_loops(&nl, fl(&p["x"]), fl(&p["y"]))), p["in"], "pointInLoops {p}");
    }
    assert_eq!(json!(loops_path_d(&nl, &fixed4)), lp["d"]);
    assert_eq!(json!(loops_path_d(&nl, &|n| format!("{n:.1}"))), lp["d2"]);
    let b = loops_box(&nl);
    same(&json!({"x0": b.0, "y0": b.1, "x1": b.2, "y1": b.3}), &lp["box"], "loopsBox");
    let b = loops_box(&[]);
    same(&json!({"x0": b.0, "y0": b.1, "x1": b.2, "y1": b.3}), &lp["boxEmpty"], "loopsBox empty");
    assert_eq!(json!(loops_path_d(&[vec![0.0, 0.0, 1.0, 1.0]], &fixed4)), lp["dNone"]);
    assert_eq!(json!(loops_path_d(&[vec![0.12345678, 1e-7, 3.00005, -0.00004, 1e21, 2.0]], &fixed4)), lp["dnum"]);
}

#[test]
fn clip_geom_and_fx_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/vectorfx_oracle.json")).unwrap();
    let mut shapes: Vec<Entity> = Vec::new();
    for s in d["shapes"].as_array().unwrap() {
        let e = ent(&s["e"]);
        let got = shape_loops(&e).map_or(Value::Null, |l| json!(l));
        same(&got, &s["loops"], &format!("shapeLoops {}", s["e"]));
        assert_eq!(json!(is_shapeable(&e)), s["ok"], "isShapeable {}", s["e"]);
        shapes.push(e);
    }
    for c in d["clipLoops"].as_array().unwrap() {
        let pick: Vec<&Entity> = c["idx"].as_array().unwrap().iter().map(|i| &shapes[i.as_u64().unwrap() as usize]).collect();
        same(&json!(clip_loops_of(&pick)), &c["out"], "clipLoopsOf");
    }
    for c in d["fx"].as_array().unwrap() {
        let mut doc = Doc::new();
        doc.load(&c["inp"]);
        assert_eq!(json!(doc_uses_fx(&doc)), c["uses"], "docUsesFx {}", c["name"]);
    }
    let m = &d["mask"];
    let ents: Vec<Entity> = m["ents"].as_array().unwrap().iter().map(ent).collect();
    let list: Vec<&Entity> = ents.iter().collect();
    let plan = mask_plan(&list).unwrap();
    assert_eq!(json!(plan.masks.iter().map(|x| x.id.clone()).collect::<Vec<_>>()), m["plan"]);
    for c in m["maskedCases"].as_array().unwrap() {
        let edit = c["edit"].as_str();
        let got = masked_out(&list, edit, c["i"].as_u64().unwrap() as usize, fl(&c["x"]), fl(&c["y"]));
        assert_eq!(json!(got), c["out"], "maskedOut {c}");
    }
    for c in m["selCases"].as_array().unwrap() {
        let sel: Vec<usize> = c["sel"].as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as usize).collect();
        let (plain, clipped) = selection_clips(&list, c["edit"].as_str(), &sel);
        assert_eq!(json!(plain), c["plain"], "selectionClips plain {c}");
        let got: Vec<Value> = clipped.iter().map(|g| json!({"key": g.key, "masks": g.masks, "ents": g.ents})).collect();
        same(&Value::Array(got), &c["clipped"], "selectionClips clipped");
    }
}
