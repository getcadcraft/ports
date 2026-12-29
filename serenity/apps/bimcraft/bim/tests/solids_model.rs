//! solids-model.js 0.17.0, the free Solid in the model (draw/solids_model.rs): addSolid, changeSolid, moveSolid, removeSolids, readSolids, faceAt,
//! faceAlong, measureLimit ("up to a face") and syncSolids (cut solids) against the JavaScript on a house of four walls, a floor, a ceiling and a
//! roof. Each scenario runs its steps as ONE change and compares what every step returned or threw and every line that changed. Expected values
//! come from the JavaScript (manifold-3d under node) in data/solids_model_oracle.json:
//!   node tests/solids_model_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::solids_model as sm;
use cc_bim::draw::solids_recipe::{Limit, RecipeSpec};
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
use serde_json::{Value as J, json};

fn r9(x: f64) -> f64 {
    (x * 1e9).round() / 1e9
}
fn n(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn v3(v: &J) -> Option<[f64; 3]> {
    v.as_array().map(|a| [n(&a[0]), n(&a[1]), n(&a[2])])
}
fn outline(v: &J) -> Vec<[f64; 3]> {
    v.as_array().map(|a| a.iter().map(|p| [n(&p[0]), n(&p[1]), p.get(2).map_or(0.0, n)]).collect()).unwrap_or_default()
}
fn limit(v: &J) -> Option<Limit> {
    v.is_object().then(|| Limit {
        guid: v["guid"].as_str().unwrap_or("").to_string(),
        point: v3(&v["point"]).unwrap_or([f64::NAN; 3]),
        normal: v3(&v["normal"]).unwrap_or([f64::NAN; 3]),
        side: n(&v["side"]),
    })
}
fn frame(v: &J) -> Option<sm::FrameIn> {
    v3(&v["o"]).map(|o| sm::FrameIn { o, x: v3(&v["x"]).unwrap_or([f64::NAN; 3]), n: v3(&v["n"]).unwrap_or([f64::NAN; 3]) })
}
fn recipe_spec(s: &J) -> RecipeSpec {
    RecipeSpec {
        kind: s["kind"].as_str().unwrap_or("").to_string(),
        outline: outline(&s["outline"]),
        category: s["category"].as_str().unwrap_or("").to_string(),
        material: s["material"].as_str().unwrap_or("").to_string(),
        cut: s["cut"].as_bool().unwrap_or(false),
        d1: s.get("d1").map_or(f64::NAN, n),
        d2: s.get("d2").map_or(f64::NAN, n),
        taper: s.get("taper").map_or(f64::NAN, n),
        limit: limit(&s["limit"]),
        axis: s["axis"].as_array().map(|a| a.iter().map(n).collect()).unwrap_or_default(),
        angle: s.get("angle").map(n),
    }
}
fn change(c: &J) -> sm::SolidChange {
    let mut ch = sm::SolidChange::default();
    ch.kind = c["kind"].as_str().map(str::to_string);
    ch.outline = c.get("outline").map(outline);
    ch.d1 = c["d1"].as_f64();
    ch.d2 = c["d2"].as_f64();
    ch.taper = c["taper"].as_f64();
    ch.limit = c.get("limit").map(limit);
    ch.axis = c["axis"].as_array().map(|a| a.iter().map(n).collect());
    ch.angle = c["angle"].as_f64();
    ch.category = c["category"].as_str().map(str::to_string);
    ch.material = c["material"].as_str().map(str::to_string);
    ch.cut = c["cut"].as_bool();
    ch.frame = c["frame"].is_object().then(|| frame(&c["frame"])).flatten();
    ch.name = c["name"].as_str().map(str::to_string);
    ch
}
fn view(s: &sm::Solid) -> J {
    let fr = &s.frame;
    json!({ "guid": s.guid, "name": s.name, "storey": s.storey, "level": s.level,
        "frame": { "o": fr.o, "x": fr.x, "y": fr.y, "n": fr.n }, "rec": s.rec.to_json(),
        "volume": s.volume.map_or(J::Null, |v| json!(v)), "limitState": s.limit_state })
}
fn pair(p: Option<([f64; 3], [f64; 3])>) -> J {
    p.map_or(J::Null, |(a, b)| json!({ "point": a, "normal": b }))
}
/// 9-digit rounding of every number, as the oracle wrote them
fn rnd(v: &J) -> J {
    match v {
        J::Number(x) => json!(r9(x.as_f64().unwrap_or(f64::NAN))),
        J::Array(a) => J::Array(a.iter().map(rnd).collect()),
        J::Object(o) => J::Object(o.iter().map(|(k, x)| (k.clone(), rnd(x))).collect()),
        _ => v.clone(),
    }
}
fn step(w: &mut W<'_>, s: &J, info: &J) -> Result<J, JsErr> {
    let g = |k: &str| s[k].as_str().unwrap_or("").to_string();
    Ok(match s["fn"].as_str().unwrap_or("") {
        "add" => {
            let sp = &s["spec"];
            let spec = sm::SolidSpec {
                recipe: recipe_spec(sp),
                storey: sp["storey"].as_u64().and_then(|i| info["levels"][i as usize].as_str()).unwrap_or("").to_string(),
                frame: frame(&sp["frame"]),
                name: sp["name"].as_str().map(str::to_string),
                guid: sp["guid"].as_str().map(str::to_string),
            };
            let (id, guid) = sm::add_solid(w, &spec)?;
            json!({ "id": id, "guid": guid })
        }
        "change" => {
            let (id, guid) = sm::change_solid(w, &g("guid"), &change(&s["ch"]))?;
            json!({ "id": id, "guid": guid })
        }
        "move" => {
            let (id, guid) = sm::move_solid(w, &g("guid"), v3(&s["by"]).unwrap_or([0.0; 3]))?;
            json!({ "id": id, "guid": guid })
        }
        "remove" => {
            let gs: Vec<String> =
                s["guids"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
            json!({ "n": sm::remove_solids(w, &gs)? })
        }
        "sync" => json!({ "changed": sm::sync_solids(w)? }),
        "read" => J::Array(sm::read_solids(w, true)?.iter().map(view).collect()),
        "readQuick" => J::Array(sm::read_solids(w, false)?.iter().map(view).collect()),
        "faceAt" => pair(sm::face_at(w, &g("guid"), v3(&s["p"]).unwrap_or([0.0; 3]))?),
        "faceAlong" => {
            let near = s["opts"]["near"].as_bool().unwrap_or(true);
            pair(sm::face_along(w, &g("guid"), v3(&s["from"]).unwrap_or([0.0; 3]), v3(&s["dir"]).unwrap_or([0.0; 3]), near)?)
        }
        "clean" => match cc_bim::draw::solids_recipe::clean_recipe(&recipe_spec(&s["spec"])) {
            Ok(r) => r.to_json(),
            Err(e) => return Err(JsErr(e.key.to_string())),
        },
        other => return Err(JsErr(format!("step {other}"))),
    })
}

#[test]
fn solids_model_matches_the_javascript() {
    let d = load("solids_model_oracle.json");
    let base = d["base"].as_str().unwrap().to_string();
    for sc in d["scenarios"].as_array().unwrap() {
        let steps = sc["steps"].as_array().unwrap().clone();
        let info = d["info"].clone();
        let want = sc["op"].clone();
        run_op(base.clone(), &want, move |w| {
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &info) {
                    Ok(v) => json!({ "ok": rnd(&v) }),
                    Err(e) => json!({ "threw": e.0 }),
                })
                .collect();
            Ok(json!({ "results": results }))
        });
    }
}

#[test]
fn solids_words_table_is_sorted() {
    let w = cc_bim::draw::solids_words::EN;
    assert!(w.windows(2).all(|p| p[0].0 < p[1].0));
    assert_eq!(cc_bim::draw::solids_words::solid_text("model.solid.name", &[]), "Solid");
}
