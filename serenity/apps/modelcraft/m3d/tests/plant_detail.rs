//! `detail.js` (`DETAIL_KINDS`, `detailSlugFor`, `plantSlugFor`, `plantLook`), `plants/plants.js` (`sizeOf`, `yearsOf`, `yearsRange`, `stageScale`, `planStage`) and
//! the `colorsKey` and `fitMatrix` of `detail-swap.js` (0.17.0), against the JS under Node: every kind, the lookups of 100+ botanical names (with hybrid marks,
//! cultivars, genus only, unknown), 1,300 species queries over type × form × foliage × size, the entourage names, 48 stage readings and 20 year ranges.
//! Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_plant_detail.mjs src/plant_detail_data.json tests/data/plant_detail_oracle.json`.

mod m4common;
use cc_m3d::plant_detail::*;
use cc_m3d::plants::{STAGES, plan_stage, size_of, stage_scale, years_of, years_range};
use m4common::same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/plant_detail_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(x: f64) -> Value {
    if x.is_nan() { Value::Null } else { json!(x) }
}
fn look_value(l: Option<Look>) -> Value {
    l.map_or(Value::Null, |l| json!({ "slug": l.slug, "leaf": l.leaf, "flower": l.flower }))
}

#[test]
fn kinds_looks_and_slugs() {
    let o = oracle();
    let data: Value = serde_json::from_str(include_str!("../src/plant_detail_data.json")).expect("data");
    let kinds = detail_kinds();
    assert_eq!(kinds.len(), list(&data["kinds"]).len());
    assert!(kinds.len() > 100);
    for (k, w) in kinds.iter().zip(list(&data["kinds"])) {
        assert_eq!(
            (k.slug.as_str(), k.cat.as_str(), k.form.as_str()),
            (w[0].as_str().unwrap_or(""), w[1].as_str().unwrap_or(""), w[2].as_str().unwrap_or(""))
        );
        same(&json!(k.size), &w[3], &k.slug);
        assert_eq!(k.starter, w[4] == json!(true));
    }
    assert!(kinds.iter().any(|k| k.starter) && kinds.iter().any(|k| !k.starter));
    let (mut hits, mut misses) = (0, 0);
    for c in list(&o["lookups"]) {
        let b = c["b"].as_str().unwrap_or("");
        let b = if b == "@undef" || b == "@noarg" { "" } else { b };
        let got = look_value(plant_look(b));
        if got.is_null() {
            misses += 1
        } else {
            hits += 1
        }
        same(&got, &c["r"], &format!("plantLook({b:?})"));
    }
    assert!(hits > 40 && misses > 3, "{hits} hits, {misses} misses");
    let mut some = 0;
    for c in list(&o["slugs"]) {
        let q = if c["o"].is_object() {
            let g = |k: &str| c["o"][k].as_str();
            PlantQuery {
                kind: g("type"),
                form: g("form"),
                foliage: g("foliage"),
                h: c["o"]["h"].as_f64().unwrap_or(0.0),
                s: c["o"]["s"].as_f64().unwrap_or(0.0),
                botanical: g("botanical").unwrap_or(""),
            }
        } else {
            PlantQuery::default()
        };
        let got = plant_slug_for(&q).map_or(Value::Null, Value::from);
        if !got.is_null() {
            some += 1;
        }
        same(&got, &c["r"], &format!("plantSlugFor({})", c["o"]));
    }
    assert!(some > 800, "{some}");
    for c in list(&o["entourage"]) {
        let s = c["s"].as_str().unwrap_or("");
        same(&detail_slug_for(s).map_or(Value::Null, Value::from), &c["r"], &format!("detailSlugFor({s:?})"));
    }
}

#[test]
fn growth_stages() {
    let o = oracle();
    let mut species: Vec<Value> = Vec::new();
    for c in list(&o["stages"]) {
        let sp = &c["sp"];
        if !species.contains(sp) {
            species.push(sp.clone());
        }
        let st = c["st"].as_str().unwrap_or("");
        let st = if st == "@undef" { "mature" } else { st };
        let (h, s) = size_of(sp, st);
        same(&json!({ "h": num(h), "s": num(s) }), &c["size"], &format!("sizeOf {sp} {st}"));
        if c["st"] != json!("@undef") {
            same(&num(years_of(sp, st)), &c["years"], &format!("yearsOf {sp} {st}"));
        } else {
            same(&num(years_of(sp, "mature")), &c["years"], "yearsOf undefined");
        }
        let (a, b) = stage_scale(sp, st, "mature");
        same(&json!({ "s": a, "h": b }), &c["scale"], &format!("stageScale {sp} {st}"));
        let (a, b) = stage_scale(sp, st, "young");
        same(&json!({ "s": a, "h": b }), &c["scaleFrom"], &format!("stageScale from young {sp} {st}"));
        let want = list(&c["plan"]);
        assert_eq!(plan_stage(st, true), want[0].as_str().unwrap_or(""));
        assert_eq!(plan_stage(st, false), want[1].as_str().unwrap_or(""), "{st}");
    }
    assert_eq!(species.len(), 8);
    assert_eq!(STAGES, ["plant", "young", "established", "mature"]);
    for c in list(&o["range"]) {
        let idx: Vec<usize> = list(&c["idx"]).iter().filter_map(|v| v.as_u64().map(|x| x as usize)).collect();
        let sel: Vec<Value> = idx.iter().filter_map(|&i| species.get(i).cloned()).collect();
        let which = c["which"].as_str().unwrap_or("");
        let got = years_range(&sel, which).map_or(Value::Null, |(a, b)| {
            let f = |x: f64| if x.is_nan() { json!("@nan") } else { json!(x) };
            json!({ "min": f(a), "max": f(b) })
        });
        same(&got, &c["r"], &format!("yearsRange {idx:?} {which}"));
    }
}

#[test]
fn swap_helpers() {
    let o = oracle();
    for c in list(&o["colorsKey"]) {
        let f = &c["found"];
        let s = |k: &str| f["colors"][k].as_str().map(str::to_string);
        let found = Found {
            bare: f["bare"] == json!(true),
            bark: s("bark"),
            leaves: s("leaves"),
            flowers: s("flowers"),
            look: f["look"].as_object().map(|l| Look {
                slug: l.get("slug").and_then(Value::as_str).unwrap_or("").to_string(),
                leaf: l.get("leaf").and_then(Value::as_str).unwrap_or("").to_string(),
                flower: l.get("flower").and_then(Value::as_str).unwrap_or("").to_string(),
            }),
            fit: [1.5, 0.5, 2.0],
        };
        assert_eq!(colors_key(&found), c["key"].as_str().unwrap_or(""));
    }
    for c in list(&o["fit"]) {
        let f = &c["fit"];
        let found =
            Found { fit: [f[0].as_f64().unwrap_or(0.0), f[1].as_f64().unwrap_or(0.0), f[2].as_f64().unwrap_or(0.0)], ..Found::default() };
        same(&json!(fit_matrix(&found)), &c["m"], "fitMatrix");
    }
}
