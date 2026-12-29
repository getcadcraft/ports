//! model-openings.js of BimCraft 0.17.0 (draw/openings17.rs) and opening-styles.js writeStyles / readStyles: addOpening, updateOpening,
//! deleteOpenings, regenOpenings, readOpenings and openingSymbol on a model with straight and curved walls; each scenario runs its steps as
//! ONE change on a copy and compares what every step returned or threw and every line that changed with what the JavaScript did.
//! Expected values come from the JavaScript, in data/openings17_*_oracle.json:
//!   node tests/openings17_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::opening_kinds::Detail;
use cc_bim::draw::opening_styles::{clean_style, read_styles, write_styles};
use cc_bim::draw::openings17::*;
use cc_bim::draw::projecting_window::Project;
use cc_bim::draw::sunshade::RawShade;
use cc_bim::draw::wall_model::read_model_walls;
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
use serde_json::{Map, Value as J, json};

fn obj(v: &J) -> Map<String, J> {
    v.as_object().cloned().unwrap_or_default()
}
fn spec_of(o: &Opening17) -> OpSpec17 {
    OpSpec17 {
        door: o.door,
        type_key: o.type_key.clone(),
        family: o.family.clone(),
        values: o.values.clone(),
        width: o.width,
        height: o.height,
        sill: o.sill,
        hand: o.hand.clone(),
        face: o.face.clone(),
        offset: o.offset,
        detail: o.detail.clone(),
        style: o.style.clone(),
        instance: o.instance.clone(),
        shade: o.shade.clone(),
        project: o.project.clone(),
        guid: o.guid.clone(),
    }
}
fn opt_f(v: &J) -> Option<f64> {
    v.as_f64()
}
fn present(c: &J, k: &str) -> bool {
    c.get(k).is_some()
}

fn step(w: &mut W<'_>, s: &J, walls: &[String]) -> Result<J, JsErr> {
    let wall = |v: &J| -> String {
        v.as_u64().map_or_else(|| v.as_str().unwrap_or("").to_string(), |k| walls.get(k as usize).cloned().unwrap_or_default())
    };
    match s["fn"].as_str().unwrap_or("") {
        "add" => {
            let sp = &s["spec"];
            let n = NewOpening17 {
                wall: wall(&sp["wall"]),
                type_key: sp["typeKey"].as_str().unwrap_or("").to_string(),
                family: sp["family"].as_str().unwrap_or("").to_string(),
                values: obj(&sp["values"]),
                instance: obj(&sp["instance"]),
                size_name: sp["sizeName"].as_str().map(str::to_string),
                offset: opt_f(&sp["offset"]),
                width: sp["width"].as_f64().unwrap_or(0.0),
                height: sp["height"].as_f64().unwrap_or(0.0),
                sill: opt_f(&sp["sill"]),
                hand: sp["hand"].as_str().unwrap_or("a").to_string(),
                face: sp["face"].as_str().unwrap_or("left").to_string(),
                guid: sp["guid"].as_str().map(str::to_string),
                opening_guid: sp["openingGuid"].as_str().map(str::to_string),
                detail: match sp.get("detail") {
                    None => None,
                    Some(J::Null) => Some(None),
                    Some(d) => Some(Some(d.clone())),
                },
                style: sp["style"].as_str().map(str::to_string),
                library: false,
            };
            let (_, g, og) = add_opening(w, &n)?;
            Ok(json!({"guid": g, "opening": og}))
        }
        "update" => {
            let c = &s["ch"];
            let ch = OpeningChange17 {
                offset: opt_f(&c["offset"]),
                width: opt_f(&c["width"]),
                height: opt_f(&c["height"]),
                sill: opt_f(&c["sill"]),
                type_key: c["typeKey"].as_str().map(str::to_string),
                family: c["family"].as_str().map(str::to_string),
                values: c.get("values").map(obj),
                instance: c.get("instance").map(obj),
                size_name: c["sizeName"].as_str().map(str::to_string),
                hand: c["hand"].as_str().map(str::to_string),
                face: c["face"].as_str().map(str::to_string),
                wall: c.get("wall").map(wall),
                detail: if present(c, "detail") {
                    Some(if c["detail"].is_null() { None } else { Some(c["detail"].clone()) })
                } else {
                    None
                },
                style: if present(c, "style") { Some(c["style"].as_str().map(str::to_string)) } else { None },
                shade: if present(c, "shade") { Some(RawShade::from_json(&c["shade"])) } else { None },
                project: if present(c, "project") { Some(Project::from_json(&c["project"])) } else { None },
            };
            let touched = update_opening(w, s["guid"].as_str().unwrap_or(""), &ch)?;
            Ok(json!({"walls": touched}))
        }
        "delete" => {
            let g: Vec<String> = s["guids"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
            Ok(json!({"walls": delete_openings(w, &g)?}))
        }
        "regen" => {
            let g = wall(&s["wall"]);
            let ws = read_model_walls(w, None)?;
            let hw = ws.iter().find(|x| x.base.guid == g).ok_or_else(|| JsErr("TypeError".into()))?;
            Ok(json!({"n": regen_openings(w, hw, None)?}))
        }
        "styles" => {
            let list: Vec<_> = s["styles"].as_array().unwrap().iter().filter_map(clean_style).collect();
            write_styles(w, &list)?;
            let read = read_styles(w)?;
            Ok(json!({"n": read.len(), "read": read.iter().map(|x| x.to_json()).collect::<Vec<_>>()}))
        }
        "read" => {
            let ws = read_model_walls(w, None)?;
            let os = read_openings(w, None, &ws)?;
            Ok(J::Array(
                os.iter()
                    .map(|o| {
                        json!({"guid": o.guid, "kind": o.kind(), "typeKey": o.type_key, "typeName": o.type_name, "opening": o.opening, "wall": o.wall_guid, "offset": o.offset,
                          "width": o.width, "height": o.height, "sill": o.sill, "hand": o.hand, "face": o.face, "name": o.name, "mark": o.mark, "family": o.family,
                          "sizeName": o.size_name, "values": o.values, "head": J::Null, "instance": o.instance, "shade": o.shade.as_ref().map_or(J::Null, |x| x.to_json()),
                          "project": o.project.as_ref().map_or(J::Null, |x| x.to_json()), "detail": o.detail.as_ref().map_or(J::Null, Detail::to_json), "style": o.style, "keynote": o.keynote})
                    })
                    .collect(),
            ))
        }
        "symbol" => {
            let ws = read_model_walls(w, None)?;
            let os = read_openings(w, None, &ws)?;
            let g = s["guid"].as_str().unwrap_or("");
            let o = os.iter().find(|x| x.guid == g).ok_or_else(|| JsErr("TypeError".into()))?;
            let hw = ws.iter().find(|x| x.base.id == o.wall).ok_or_else(|| JsErr("TypeError".into()))?;
            let sym = opening_symbol(&spec_of(o), hw);
            Ok(
                json!({"lines": sym.lines, "arcs": sym.arcs.iter().map(|a| json!({"c": a.c, "r": a.r, "a0": a.a0, "a1": a.a1})).collect::<Vec<_>>(), "thin": sym.thin, "dashed": sym.dashed, "poly": sym.poly}),
            )
        }
        other => panic!("unknown step {other}"),
    }
}

fn run_file(file: &str) -> usize {
    let base = common_e::load("openings17_base_oracle.json");
    let walls: Vec<String> = base["info"]["walls"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
    let _ = f(&J::Null);
    let d = load(file);
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let steps = sc["steps"].as_array().unwrap().clone();
        let walls = walls.clone();
        run_op(base["text"].as_str().unwrap().to_string(), &sc["op"], move |w| {
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &walls) {
                    Ok(v) => json!({"ok": v}),
                    Err(e) => json!({"threw": e.0}),
                })
                .collect();
            Ok(json!({"results": results}))
        });
        n += 1;
    }
    n
}

#[test]
fn openings_doors() {
    assert_eq!(run_file("openings17_part1_oracle.json"), 1);
}
#[test]
fn openings_windows_and_refusals() {
    assert_eq!(run_file("openings17_part2_oracle.json"), 3);
}
#[test]
fn openings_curved_detail_style() {
    assert_eq!(run_file("openings17_part3_oracle.json"), 4);
}
#[test]
fn openings_update_basic_and_wall() {
    assert_eq!(run_file("openings17_part4_oracle.json"), 3);
}
#[test]
fn openings_update_detail_shade_project() {
    assert_eq!(run_file("openings17_part5_oracle.json"), 2);
}
#[test]
fn openings_family_delete_regen() {
    assert_eq!(run_file("openings17_part6_oracle.json"), 3);
}
#[test]
fn opening_symbols() {
    assert_eq!(run_file("openings17_part7_oracle.json"), 1);
}
