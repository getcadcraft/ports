//! solids-model.js 0.17.0, the recipe of a free Solid (draw/solids_recipe.rs): exactArea, cleanRecipe, recipeVolume, toWorld and toLocal against the
//! JavaScript. Expected values come from the JavaScript in data/solids_recipe_oracle.json:
//!   node tests/solids_recipe_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::solids_recipe as sr;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

/// JavaScript's `Number(v)` of a JSON value
fn jn(v: &J) -> f64 {
    match v {
        J::Null => f64::NAN,
        J::String(s) => cc_bim::js::str_num(s),
        J::Number(_) => f(v),
        J::Bool(b) => f64::from(u8::from(*b)),
        _ => f64::NAN,
    }
}
fn outline(v: &J) -> Vec<[f64; 3]> {
    v.as_array().map(|a| a.iter().map(|p| [jn(&p[0]), jn(&p[1]), p.get(2).map_or(0.0, jn)]).collect()).unwrap_or_default()
}
fn v3(v: &J) -> [f64; 3] {
    [jn(&v[0]), jn(&v[1]), jn(&v[2])]
}
fn spec(s: &J) -> sr::RecipeSpec {
    sr::RecipeSpec {
        kind: s["kind"].as_str().unwrap_or("").to_string(),
        outline: outline(&s["outline"]),
        category: s["category"].as_str().unwrap_or("").to_string(),
        material: s
            .get("material")
            .map_or(String::new(), |m| m.as_f64().map_or_else(|| m.as_str().unwrap_or("").to_string(), |n| cc_bim::js::num_str(n))),
        cut: s.get("cut").is_some_and(|c| c.as_bool().unwrap_or_else(|| c.as_f64().is_some_and(|x| x != 0.0))),
        d1: s.get("d1").map_or(f64::NAN, jn),
        d2: s.get("d2").map_or(f64::NAN, jn),
        taper: s.get("taper").map_or(f64::NAN, jn),
        limit: s.get("limit").map(|l| sr::Limit {
            guid: l["guid"].as_str().unwrap_or("").to_string(),
            point: v3(&l["point"]),
            normal: v3(&l["normal"]),
            side: jn(&l["side"]),
        }),
        axis: s.get("axis").and_then(J::as_array).map(|a| a.iter().map(jn).collect()).unwrap_or_default(),
        angle: s.get("angle").map(jn),
    }
}
fn frame(v: &J) -> sr::Frame {
    sr::Frame { o: v3(&v["o"]), x: v3(&v["x"]), y: v3(&v["y"]), n: v3(&v["n"]) }
}

#[test]
fn solids_recipe_matches_the_javascript() {
    let d = load("solids_recipe_oracle.json");
    let c = &d["cases"];
    let mut made = Vec::new();
    for x in c["clean"].as_array().unwrap() {
        let name = format!("clean {}", x["spec"]);
        match sr::clean_recipe(&spec(&x["spec"])) {
            Ok(r) => {
                close(&r.to_json(), &x["out"]["ok"], &name);
                made.push(r);
            }
            Err(e) => {
                assert_eq!(Some(e.key), x["out"]["threw"].as_str(), "{name}");
                close(&e.max.map_or(J::Null, |m| json!({ "max": m })), &x["out"]["fill"], &name);
            }
        }
    }
    for (x, r) in c["volume"].as_array().unwrap().iter().zip(&made) {
        close(&json!(sr::recipe_volume(r)), &x["out"]["ok"], &format!("volume {}", x["rec"]));
    }
    for x in c["area"].as_array().unwrap() {
        close(&json!(sr::exact_area(&outline(&x["outline"]))), &x["out"]["ok"], &format!("area {}", x["outline"]));
    }
    for x in c["frame"].as_array().unwrap() {
        let fr = frame(&x["F"]);
        let w = sr::to_world(&fr, f(&x["u"]), f(&x["v"]), f(&x["z"]));
        close(&json!(w), &x["w"], "toWorld");
        close(&json!(sr::to_local(&fr, w)), &x["l"], "toLocal");
    }
}
