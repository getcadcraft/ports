//! type-pack.js 0.17.0 on a model (draw/type_pack_make.rs) against the JavaScript: wallTypeChoices, packRecipe, typeLineId, makeTypePack,
//! importTypesInto, the first half of importTypePack, mergeJ, and the format check on packs that carry 0.17 families. Each scenario runs its
//! steps in ONE change on a copy of a base model and compares what every step returned or threw and every line changed.
//! Expected values come from the JavaScript, in data/type_pack_make_oracle.json:
//!   node tests/type_pack_make_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::classify_model as cm;
use cc_bim::draw::type_pack_make as tp;
use cc_bim::draw::type_pack_read::read_type_pack;
use cc_bim::draw::type_values::{TypeValue, read_type_values, type_value_id, write_type_values};
use cc_bim::draw::wall_assemblies as wa;
use cc_bim::draw::writer::{W, row};
use cc_bim::family_model::{read_family, store_family};
use cc_bim::wapi::P;
use common_e::{close, load, run_op};
use serde_json::{Value as J, json};

fn s_of(v: &J, k: &str) -> String {
    v.get(k).and_then(J::as_str).unwrap_or("").to_string()
}
fn strs(v: Option<&J>) -> Vec<String> {
    v.and_then(J::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}
fn custom(w: &mut W<'_>) -> Vec<J> {
    wa::read_assemblies(w, "wall").unwrap().iter().map(|r| r.to_json()).collect()
}
fn opts_of(o: &J) -> tp::PackOpts {
    tp::PackOpts {
        keys: o.get("keys").and_then(J::as_array).map(|_| strs(o.get("keys"))),
        families: match o.get("families") {
            Some(J::String(_)) => Some(tp::FamilySel::All),
            Some(J::Array(_)) => Some(tp::FamilySel::Keys(strs(o.get("families")))),
            _ => None,
        },
        values: match o.get("values") {
            Some(J::String(_)) => Some(tp::ValueSel::All),
            Some(J::Array(_)) => Some(tp::ValueSel::Ids(strs(o.get("values")))),
            _ => None,
        },
        name: s_of(o, "name"),
        made: "2026-12-30".into(),
    }
}
fn step(w: &mut W<'_>, s: &J, results: &[J], wall_ids: &[cc_io_ifc::model::Id]) -> Result<J, JsErr> {
    let from = |s: &J| s.get("from").and_then(J::as_u64).map(|i| results[i as usize]["ok"].clone());
    Ok(match s["fn"].as_str().unwrap_or("") {
        "addType" => json!({ "id": wa::write_assembly(w, &s["recipe"], None)?.id }),
        "writeMaterials" => {
            let mut mats = wa::read_materials(w, &[])?;
            mats.extend(s["mats"].as_array().cloned().unwrap_or_default());
            wa::write_materials(w, &mats)?;
            json!(true)
        }
        "setCode" => {
            let id = tp::type_line_id(w, &s_of(s, "key"))?.ok_or_else(|| JsErr("no type".into()))?;
            json!(cm::set_code(w, id, &s_of(s, "system"), &s_of(s, "code"), &s_of(s, "title"), false, None, &s_of(s, "edition"))?)
        }
        "setValues" => {
            let mut m = read_type_values(w);
            let list: Vec<TypeValue> = s["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| TypeValue { name: s_of(v, "name"), expr: s_of(v, "expr"), unit: s_of(v, "unit") })
                .collect();
            m.set(&type_value_id(&s_of(s, "kind"), &s_of(s, "key")), list);
            write_type_values(w, &m)?;
            json!(true)
        }
        "setWallType" => {
            let id = wall_ids[s["wall"].as_u64().unwrap() as usize];
            w.upsert_pset(id, "CadCraft_Wall", &[row("TypeKey", "IFCIDENTIFIER", P::s(&s_of(s, "key")))])?;
            json!(true)
        }
        "writeRec" => cm::write_project_classification(w, &s["rec"])?,
        "store" => {
            let mut f = read_family(&s["recipe"]).family.unwrap();
            json!(store_family(w, &mut f, false)?)
        }
        "choices" => J::Array(tp::wall_type_choices(w, None)?),
        "packRecipe" => {
            let c = custom(w);
            tp::pack_recipe(w, &s_of(s, "key"), &c, None)?.unwrap_or(J::Null)
        }
        "typeLineId" => tp::type_line_id(w, &s_of(s, "key"))?.map_or(J::Null, |i| json!(i)),
        "make" => tp::make_type_pack(w, &opts_of(&s["opts"]), None)?,
        "import" | "importPack" => {
            let pack = from(s).unwrap_or_else(|| s["pack"].clone());
            tp::import_types_into(w, &pack, &s_of(s, "conflict"), &mut Vec::new())?
        }
        "importMain" => {
            let input = from(s).unwrap_or_else(|| s["input"].clone());
            tp::import_type_pack_in(w, &input, &s_of(s, "conflict"), &mut Vec::new())?
        }
        "fixedTwice" => {
            let pk = from(s).unwrap();
            let mut f = Vec::new();
            let a = tp::import_types_into(w, &pk, "copy", &mut f)?;
            json!({ "a": a, "f": f.len(), "same": f.iter().all(|g| !g.is_empty()) })
        }
        other => panic!("unknown step {other}"),
    })
}

#[test]
fn type_packs_on_a_model_match_the_javascript() {
    let d = load("type_pack_make_oracle.json");
    let bases = load("wall_write_bases_oracle.json");
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap().to_string();
        let text = bases["info"][sc["base"].as_str().unwrap()]["text"].as_str().unwrap().to_string();
        let steps = sc["steps"].as_array().unwrap().clone();
        let want = sc["op"]["result"]["results"].clone();
        run_op(text, &sc["op"], move |w| {
            let wall_ids = w.api.ids("IFCWALL", false);
            let mut results: Vec<J> = Vec::new();
            for (i, s) in steps.iter().enumerate() {
                let r = match step(w, s, &results, &wall_ids) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                };
                close(&r, &want[i], &format!("{name}: step {i} ({})", s["fn"]));
                results.push(r);
            }
            Ok(json!({ "results": results }))
        });
        n += 1;
    }
    assert!(n >= 13);
}

#[test]
fn the_format_check_reads_packs_with_0_17_families_like_the_javascript() {
    let d = load("type_pack_make_oracle.json");
    let mut good = 0;
    for r in d["reads"].as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        let mut input = r["input"].clone();
        if let Some(t) = input.get("$text").and_then(J::as_str) {
            input = J::String(t.to_string());
        }
        if let Some(n) = input.get("$families").and_then(J::as_u64) {
            let fams: Vec<J> = (0..n)
                .map(|i| {
                    json!({"format":"cadcraft-family","version":1,"key":format!("fam-{i}"),"name":format!("fam-{i}"),"kind":"generic","host":"none",
                    "params":[{"key":"W","kind":"length","value":100}],
                    "solids":[{"id":"s1","op":"box","style":"solid","x0":"0","y0":"0","z0":"0","x1":"W","y1":"300","z1":"400"}],"booleans":[]})
                })
                .collect();
            input = json!({"format":"cadcraft-type-pack","version":1,"name":"p","made":"2026-12-30","unit":"mm","materials":[],"types":[],"families":fams});
        }
        let got = read_type_pack(&input).to_json();
        if got["ok"] == json!(true) {
            good += 1;
        }
        close(&got, &r["out"], name);
    }
    assert!(good >= 8);
}

#[test]
fn merge_j_joins_the_journals_of_two_changes_like_the_javascript() {
    let d = load("type_pack_make_oracle.json");
    let bases = load("wall_write_bases_oracle.json");
    let m = &d["merged"];
    let mut api = common_e::open(bases["info"]["open"]["text"].as_str().unwrap().to_string());
    let mut w = W::new(&mut api).unwrap();
    let (_, j1) = w.run(|w| wa::write_assembly(w, &m["recipes"][0], None).map(|x| x.id)).unwrap();
    let (_, j2) = w
        .run(|w| {
            wa::write_assembly(w, &m["recipes"][1], None)?;
            let mats = wa::read_materials(w, &[])?;
            wa::write_materials(w, &mats)?;
            Ok(0.0)
        })
        .unwrap();
    let only =
        |j: &cc_bim::draw::writer::Journal| json!({ "created": j.created, "before": j.before.iter().map(|(i, _)| *i).collect::<Vec<_>>() });
    close(&only(&j1), &m["a"], "a");
    close(&only(&j2), &m["b"], "b");
    let merged = tp::merge_j(Some(j1.clone()), Some(j2.clone())).unwrap();
    close(&only(&merged), &m["merged"], "merged");
    assert!(tp::merge_j(None, Some(j2.clone())).is_some() && tp::merge_j(Some(j1), None).is_some() && tp::merge_j(None, None).is_none());
}
