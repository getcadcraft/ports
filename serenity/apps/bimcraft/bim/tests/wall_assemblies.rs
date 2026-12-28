//! wall-assemblies.js and the modules it stands on (record-contract.js, project-materials.js, the through-show.js cleaners,
//! walls/lod.js `isLod`, roof-eaves.js, res-gutters-set.js, quantities/typedata.js `cleanTypeData`) against the JavaScript:
//! `tests/data/wall_assemblies_oracle.json`, made by `tests/wall_assemblies_oracle.mjs` (the 0.17.0 JavaScript under node:
//! `node tests/wall_assemblies_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>`). Floats to 1e-9.

mod common_e;

use cc_bim::draw::wall_assemblies as wa;
use cc_bim::draw::writer::W;
use common_e::{close, edits, load, read_op, run_op};
use serde_json::{Value as J, json};

fn input(c: &J) -> Option<&J> {
    if c["undef"] == true { None } else { Some(&c["in"]) }
}

#[test]
fn validate_assembly_matches_the_javascript() {
    let d = load("wall_assemblies_oracle.json");
    let mut n = 0;
    for (i, c) in d["validate"].as_array().unwrap().iter().enumerate() {
        let got = wa::validate_assembly(&c["input"]);
        let want = &c["out"];
        match (got, want.get("threw")) {
            (Ok(v), None) => close(&v, &want["ok"], &format!("validate[{i}]")),
            (Err(e), Some(t)) => {
                assert_eq!(e.message, t.as_str().unwrap(), "validate[{i}] message {}", c["input"]);
                assert_eq!(e.issue.as_deref(), want["issue"].as_str(), "validate[{i}] issue");
            }
            (Ok(v), Some(t)) => panic!("validate[{i}]: Rust accepted {v}, the JavaScript threw {t}"),
            (Err(e), None) => panic!("validate[{i}]: Rust threw {:?} on {}, the JavaScript accepted", e.message, c["input"]),
        }
        n += 1;
    }
    assert_eq!(n, d["validate"].as_array().unwrap().len());
}

#[test]
fn small_cleaners_match_the_javascript() {
    let d = load("wall_assemblies_oracle.json");
    for c in d["showOn"].as_array().unwrap() {
        let v = input(c);
        close(&wa::clean_show_on(v), &c["clean"], &format!("showOn {}", c["in"]));
        assert_eq!(wa::show_on_text(v), c["text"].as_str().unwrap(), "showOnText {}", c["in"]);
    }
    for c in d["showAs"].as_array().unwrap() {
        assert_eq!(wa::clean_show_as(Some(&c["in"])), c["out"].as_str().unwrap(), "showAs {}", c["in"]);
    }
    for c in d["lods"].as_array().unwrap() {
        assert_eq!(wa::is_lod(&c["in"]), c["out"].as_bool().unwrap(), "isLod {}", c["in"]);
    }
    for c in d["eaves"].as_array().unwrap() {
        let got = wa::clean_eaves(input(c)).unwrap_or(J::Null);
        close(&got, &c["out"], &format!("eaves {}", c["in"]));
    }
    for c in d["gutters"].as_array().unwrap() {
        let v = input(c);
        close(&wa::clean_gutters(v).unwrap_or(J::Null), &c["clean"]["ok"], &format!("gutters {}", c["in"]));
        close(&wa::type_gutters(v).unwrap_or(J::Null), &c["type"]["ok"], &format!("typeGutters {}", c["in"]));
    }
    for c in d["typedata"].as_array().unwrap() {
        let (data, errors) = wa::clean_type_data(input(c));
        close(&json!({ "data": data, "errors": errors }), &c["out"], &format!("typedata {}", c["in"]));
    }
    for c in d["recordErrors"].as_array().unwrap() {
        let e = wa::record_error(c["kind"].as_str().unwrap(), c["reason"].as_str().unwrap());
        assert_eq!(e.message, c["message"].as_str().unwrap());
        assert_eq!(e.issue.as_deref(), c["issue"].as_str());
    }
    for c in d["versions"].as_array().unwrap() {
        let r = wa::check_record_version(&c["value"], c["kind"].as_str().unwrap(), c["legacy"].as_bool().unwrap());
        match (r, c["out"].get("threw")) {
            (Ok(()), None) => {}
            (Err(e), Some(t)) => {
                assert_eq!(e.message, t.as_str().unwrap());
                assert_eq!(e.issue.as_deref(), c["out"]["issue"].as_str());
            }
            (r, _) => panic!("checkRecordVersion {}: {r:?} vs {}", c["value"], c["out"]),
        }
    }
    for c in d["parseRec"].as_array().unwrap() {
        let raw = cc_bim::wapi::P::s(c["raw"].as_str().unwrap());
        let r = wa::parse_record(&raw, c["kind"].as_str().unwrap(), c["legacy"].as_bool().unwrap());
        match (r, c["out"].get("threw")) {
            (Ok(v), None) => close(&v, &c["out"]["ok"], "parseRecord"),
            (Err(e), Some(t)) => assert_eq!(e.message, t.as_str().unwrap()),
            (r, _) => panic!("parseRecord {}: {r:?} vs {}", c["raw"], c["out"]),
        }
    }
}

#[test]
fn materials_pure_parts_match_the_javascript() {
    let d = load("wall_assemblies_oracle.json");
    for c in d["normalize"].as_array().unwrap() {
        close(&wa::normalize_layer(&c["in"]), &c["out"], &format!("normalizeLayer {}", c["in"]));
    }
    for c in d["legacy"].as_array().unwrap() {
        assert_eq!(wa::legacy_material_id(Some(&c["in"])), c["out"].as_str().unwrap(), "legacyMaterialId {}", c["in"]);
    }
    for c in d["validateMat"].as_array().unwrap() {
        let got = wa::validate_material(input(c).unwrap_or(&J::Null));
        // an undefined input is a TypeError in the JS (`input?.` makes it an empty one): both refuse
        match (got, c["out"].get("threw")) {
            (Ok(v), None) => close(&v, &c["out"]["ok"], &format!("validateMaterial {}", c["in"])),
            (Err(e), Some(t)) => assert_eq!(e.message, t.as_str().unwrap(), "validateMaterial {}", c["in"]),
            (r, _) => panic!("validateMaterial {}: {r:?} vs {}", c["in"], c["out"]),
        }
    }
    for c in d["background"].as_array().unwrap() {
        let m = if c["in"].is_null() { None } else { Some(&c["in"]) };
        assert_eq!(wa::material_background(m), c["out"].as_str().unwrap(), "materialBackground {}", c["in"]);
    }
    assert_eq!(wa::starter_materials().len(), 13);
    assert_eq!(wa::extra_materials().len(), 5);
}

fn variant_text(d: &J, name: &str) -> String {
    let v = d["variants"].as_array().unwrap().iter().chain(d["libTexts"].as_array().unwrap()).find(|v| v[0] == name).unwrap();
    edits(d["text"].as_str().unwrap(), &v[1])
}

fn recs_json(list: Vec<wa::AsmRecord>) -> J {
    J::Array(list.iter().map(wa::AsmRecord::to_json).collect())
}
/// the records with their GlobalId hidden (a fresh one is random)
fn masked(list: Vec<wa::AsmRecord>) -> J {
    let mut j = recs_json(list);
    for r in j.as_array_mut().unwrap() {
        r["guid"] = json!("<guid>");
    }
    j
}

#[test]
fn records_match_the_javascript() {
    let d = load("wall_assemblies_oracle.json");
    let mut n = 0;
    for op in d["records"].as_array().unwrap() {
        let text = variant_text(&d, op["variant"].as_str().unwrap());
        if let Some(kind) = op["kind"].as_str() {
            read_op(text, op, |w: &mut W<'_>| {
                let all = wa::read_assembly_records(w, kind)?;
                let sound = wa::read_assemblies(w, kind)?;
                Ok(json!({ "all": recs_json(all), "sound": recs_json(sound) }))
            });
        } else {
            read_op(text, op, |w: &mut W<'_>| wa::assert_assemblies_editable(w).map(|()| json!("ok")));
        }
        n += 1;
    }
    assert_eq!(n, 80);
}

fn written(r: wa::Written) -> J {
    json!({ "id": r.id, "set": r.set, "type": r.ty })
}

#[test]
fn write_assembly_matches_the_javascript() {
    let d = load("wall_assemblies_oracle.json");
    let mut n = 0;
    for op in d["writes"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap();
        let text = variant_text(&d, op["variant"].as_str().unwrap());
        let calls: Vec<(J, Option<String>)> =
            op["calls"].as_array().unwrap().iter().map(|c| (c["input"].clone(), c["guid"].as_str().map(str::to_string))).collect();
        run_op(text, op, |w: &mut W<'_>| match name {
            "write-twice-same-key" => {
                let a = wa::write_assembly(w, &calls[0].0, None)?;
                let b = wa::write_assembly(w, &calls[1].0, None)?;
                Ok(json!({ "a": a.id, "b": b.id, "again": masked(wa::read_assembly_records(w, "wall")?) }))
            }
            "write-twice-name-clash" | "write-update-existing-material-rel" => {
                for c in &calls {
                    wa::write_assembly(w, &c.0, c.1.as_deref())?;
                }
                Ok(J::Null)
            }
            "write-then-read-all" => {
                for c in &calls {
                    wa::write_assembly(w, &c.0, c.1.as_deref())?;
                }
                Ok(json!({
                    "w": masked(wa::read_assemblies(w, "wall")?),
                    "r": masked(wa::read_assemblies(w, "roof")?),
                    "f": masked(wa::read_assemblies(w, "floor")?),
                    "c": masked(wa::read_assemblies(w, "ceiling")?),
                }))
            }
            _ => Ok(written(wa::write_assembly(w, &calls[0].0, calls[0].1.as_deref())?)),
        });
        n += 1;
    }
    assert_eq!(n, 20);
}

#[test]
fn material_library_matches_the_javascript() {
    let d = load("wall_assemblies_oracle.json");
    for op in d["libs"].as_array().unwrap() {
        let text = variant_text(&d, op["variant"].as_str().unwrap());
        let extra: Vec<J> = op["additional"].as_array().unwrap().clone();
        read_op(text, op, |w: &mut W<'_>| wa::read_materials(w, &extra).map(J::Array).map_err(|e| cc_bim::api::JsErr(e.message)));
    }
    for op in d["matOps"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap();
        let text = variant_text(&d, op["variant"].as_str().unwrap());
        let inp = op["input"].clone();
        run_op(text, op, |w: &mut W<'_>| match name {
            "write-materials-starters" | "write-materials-corrupt" => {
                let m = wa::read_materials(w, &[]).map_err(|e| cc_bim::api::JsErr(e.message))?;
                wa::write_materials(w, &m)?;
                Ok(J::Null)
            }
            "save-material-new" | "save-material-change" => Ok(json!({ "saved": wa::save_material(w, &inp)? })),
            "save-material-clash" | "save-material-invalid" => {
                wa::save_material(w, &inp)?;
                Ok(J::Null)
            }
            "save-material-renames-ifc" => {
                let l = wa::write_material_layers(w, &[json!({ "mat": "gypsum", "t": 10, "function": "finish" })])?;
                let s = wa::save_material(w, &inp)?;
                Ok(json!({ "l": l, "s": s }))
            }
            "material-layers" => Ok(json!({ "ids": wa::write_material_layers(w, &[
                json!({ "mat": "gypsum", "t": 10, "function": "finish" }),
                json!({ "mat": "air", "t": 25, "function": "finish", "kind": "cavity", "ventilation": "ventilated" }),
                json!({ "mat": "air", "t": 25, "function": "insulation", "ventilation": "unventilated" }),
                json!({ "mat": "air", "t": 25 }),
                json!({ "mat": "membrane", "t": 0, "function": "membrane" }),
                json!({ "mat": "gypsum", "t": 10 }),
            ])? })),
            "material-layers-missing" => {
                // the JS returns the array, and `run` spreads it into the result
                let ids = wa::write_material_layers(w, &[json!({ "mat": "Nope", "t": 10 })])?;
                Ok(J::Object(ids.iter().enumerate().map(|(i, x)| (i.to_string(), json!(x))).collect()))
            }
            "material-entity-twice" => {
                let m = wa::read_materials(w, &[]).map_err(|e| cc_bim::api::JsErr(e.message))?;
                let a = wa::material_entity(w, &m[0])?;
                let b = wa::material_entity(w, &m[0])?;
                let c = wa::material_entity(w, &m[1])?;
                Ok(json!({ "a": a, "b": b, "c": c }))
            }
            other => panic!("unknown op {other}"),
        });
    }
}
