//! struct-types.js (the member catalogue, specs, profiles, types) and model-columns.js of BimCraft 0.17.0 against the release's own answers
//! (tests/data/fp21b3_cols_oracle.json, made by tests/fp21b3_cols_oracle.mjs on the base model tests/data/fp21b3_base.ifc):
//!   node tests/fp21b3_bases.mjs tests/data <release folder>
//!   node tests/fp21b3_cols_oracle.mjs tests/data <scratch dir> <release folder>
mod common_e;
use cc_bim::api::R;
use cc_bim::draw::model_columns as mc;
use cc_bim::draw::struct_types as st;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, open, run_op};
use serde_json::{Value as J, json};

fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn n(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn s(v: &J) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn min_in(v: &J) -> st::MemberIn {
    let d = st::MemberIn::default();
    st::MemberIn {
        shape: v.get("shape").map_or(d.shape.clone(), s),
        width: v
            .get("width")
            .map_or(d.width, |x| if x.is_string() { x.as_str().and_then(|t| t.parse().ok()).unwrap_or(f64::NAN) } else { n(x) }),
        depth: v
            .get("depth")
            .map_or(d.depth, |x| if x.is_string() { x.as_str().and_then(|t| t.parse().ok()).unwrap_or(f64::NAN) } else { n(x) }),
        section: v.get("section").map_or(d.section.clone(), s),
        material: v.get("material").map_or(d.material.clone(), s),
        profile_id: v.get("profileId").map_or(d.profile_id.clone(), s),
    }
}
fn spec_json(sp: &st::MemberSpec) -> J {
    let mut o = json!({"shape": sp.shape, "width": sp.width, "depth": sp.depth, "section": sp.section, "material": sp.material, "area": sp.area, "mass": sp.mass, "name": sp.name});
    o["rec"] = match sp.rec {
        None => J::Null,
        Some(r) => json!({"name": r.name}),
    };
    o
}
fn spec_of(w: &mut W<'_>, v: &J) -> R<st::MemberSpec> {
    st::member_spec(&min_in(v), Some(w))
}
fn guid_at(w: &mut W<'_>, i: usize) -> String {
    mc::read_columns(w, None).unwrap()[i].guid.clone().unwrap()
}
fn col_at(w: &mut W<'_>, i: usize) -> mc::Column {
    mc::read_columns(w, None).unwrap()[i].clone()
}
fn change_of(v: &J, w: &mut W<'_>) -> mc::ColumnChange {
    let _ = w;
    let mut c = mc::ColumnChange::default();
    if let Some(a) = v.get("at").and_then(J::as_array) {
        c.at = Some([n(&a[0]), n(&a[1])]);
    }
    let g = |k: &str| v.get(k).map(n);
    c.shape = v.get("shape").map(s);
    c.profile_id = v.get("profileId").map(s);
    c.width = g("width");
    c.depth = g("depth");
    c.angle = g("angle");
    c.top_level = v.get("topLevel").map(s);
    c.top_offset = g("topOffset");
    c.height = g("height");
    c.base_offset = g("baseOffset");
    c.section = v.get("section").map(s);
    c.material = v.get("material").map(s);
    c.on_ground = v.get("onGround").and_then(J::as_bool);
    c.show_on = v.get("showOn").cloned();
    c.show_as = v.get("showAs").map(s);
    c
}

#[test]
fn catalogue_and_specs() {
    let o = load("fp21b3_cols_oracle.json");
    let p = &o["pure"];
    let fam: Vec<J> = st::section_families().iter().map(|(id, src)| json!({"id": id, "source": src})).collect();
    close(&json!(fam), &p["fam"], "families");
    for (f_, want) in p["names"].as_object().unwrap() {
        let l = st::section_names(f_);
        let got = json!({"n": l.len(), "first": l.first(), "last": l.last(), "mid": l.get(l.len() >> 1)});
        close(&got, want, &format!("names {f_}"));
    }
    assert!(st::section_names("nothing").is_empty());
    for (k, v) in p["labels"].as_object().unwrap() {
        assert_eq!(&st::section_label(k), v.as_str().unwrap(), "label {k}");
    }
    for r in p["records"].as_array().unwrap() {
        let name = r[0].as_str().unwrap();
        let got = st::section_record(name);
        assert_eq!(got.is_some(), !r[1].is_null(), "record {name}");
        if let Some(g) = got {
            assert_eq!(g.name, r[1]["name"].as_str().unwrap(), "record {name}");
            assert_eq!(g.family, r[1]["family"].as_str().unwrap(), "record {name}");
            assert_eq!(g.kind, r[1]["kind"].as_str().unwrap(), "record {name}");
            if let Some(d) = r[1].get("d") {
                close(&json!(g.d()), d, &format!("record {name}.d"));
            }
        }
    }
    for r in p["sizeText"].as_array().unwrap() {
        let u = n(&r[0]);
        let unit = if u == 0.0 { Some(1.0) } else { Some(u) };
        assert_eq!(st::size_text_unit(unit, n(&r[1])), r[2].as_str().unwrap(), "sizeText {r}");
        assert_eq!(st::size_text_unit(None, n(&r[1])), r[3].as_str().unwrap(), "sizeText none {r}");
    }
    let mut api = open(base());
    let mut w = W::new(&mut api).unwrap();
    let keys: Vec<J> = st::member_profiles(&mut w).unwrap().iter().map(|p| json!([p.id, st::profile_key(p)])).collect();
    close(&json!(keys), &p["profiles"], "profiles");
    for r in p["specs"].as_array().unwrap() {
        let name = format!("spec {}", r["s"]);
        let min = min_in(&r["s"]);
        for (key, with) in [("noW", false), ("withW", true)] {
            let got = if with { st::member_spec(&min, Some(&mut w)) } else { st::member_spec(&min, None) };
            let want = &r[key];
            match (got, want.get("threw")) {
                (Err(e), Some(t)) => assert_eq!(&e.0, t.as_str().unwrap(), "{name} {key}"),
                (Err(e), None) => panic!("{name} {key}: Rust threw {}", e.0),
                (Ok(_), Some(t)) => panic!("{name} {key}: JS threw {t}"),
                (Ok(sp), None) => {
                    let mut w_ = want.clone();
                    if let Some(o) = w_.as_object_mut() {
                        o.retain(|k, _| {
                            ["shape", "width", "depth", "section", "material", "area", "mass", "name", "rec"].contains(&k.as_str())
                        });
                        if let Some(rec) = o.get_mut("rec").filter(|x| !x.is_null()) {
                            *rec = json!({"name": rec["name"]});
                        }
                    }
                    close(&spec_json(&sp), &w_, &format!("{name} {key}"));
                    if with && let Some(loops) = r.get("loops").filter(|l| !l.is_null()) {
                        let ls = st::section_loops(&sp);
                        close(&json!(ls), loops, &format!("{name} loops"));
                        if let Some(p) = &sp.profile {
                            assert_eq!(&st::profile_key(p), r["key"].as_str().unwrap(), "{name} key");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn columns_read() {
    let o = load("fp21b3_cols_oracle.json");
    let info = &o["info"];
    for r in o["read"].as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        let mut api = open(base());
        let mut w = W::new(&mut api).unwrap();
        let st_ = |i: usize| f(&info["levels"][i]["id"]);
        let got: J = match name {
            "all" => json!(mc::read_columns(&mut w, None).unwrap().iter().map(col_json).collect::<Vec<_>>()),
            "l1" => json!(mc::read_columns(&mut w, Some(st_(0))).unwrap().iter().map(col_json).collect::<Vec<_>>()),
            "l2" => json!(mc::read_columns(&mut w, Some(st_(1))).unwrap().iter().map(col_json).collect::<Vec<_>>()),
            "none" => json!(mc::read_columns(&mut w, Some(99999.0)).unwrap().iter().map(col_json).collect::<Vec<_>>()),
            "shows" => json!(mc::column_type_shows(&mut w).unwrap().len()),
            "heights" => {
                let lv = vec![
                    cc_bim::draw::levels::Level {
                        id: st_(0),
                        guid: info["levels"][0]["guid"].as_str().map(String::from),
                        name: String::new(),
                        elevation: 0.0,
                        height: 0.0,
                        own: true,
                    },
                    cc_bim::draw::levels::Level {
                        id: st_(1),
                        guid: info["levels"][1]["guid"].as_str().map(String::from),
                        name: String::new(),
                        elevation: 3000.0,
                        height: 0.0,
                        own: true,
                    },
                ];
                json!(mc::read_columns(&mut w, None).unwrap().iter().map(|c| mc::height_of(&lv, c)).collect::<Vec<_>>())
            }
            _ => panic!("{name}"),
        };
        let want = if name == "shows" { json!(r["r"].as_array().unwrap().len()) } else { r["r"].clone() };
        close(&got, &want, name);
    }
}
fn col_json(c: &mc::Column) -> J {
    json!({"id": c.id, "guid": c.guid, "storey": c.storey, "at": c.at, "shape": c.shape, "profileId": c.profile_id, "width": c.width, "depth": c.depth, "angle": c.angle,
        "topLevel": c.top_level, "topOffset": c.top_offset, "height": c.height, "baseOffset": c.base_offset, "section": c.section, "material": c.material, "typeName": c.type_name, "onGround": c.on_ground, "h": c.h})
}

fn show_of(v: &J) -> mc::ShowChange {
    mc::ShowChange { show_on: v.get("showOn").cloned(), show_as: v.get("showAs").cloned() }
}

#[test]
fn columns_ops() {
    let o = load("fp21b3_cols_oracle.json");
    let info = o["info"].clone();
    let text = base();
    for op in o["ops"].as_array().unwrap() {
        let steps = op["steps"].as_array().unwrap().clone();
        let info = info.clone();
        run_op(text.clone(), op, move |w| {
            let mut out: Vec<J> = Vec::new();
            for st_ in &steps {
                let lv = |i: u64| f(&info["levels"][i as usize]["id"]);
                let r: J = match st_["fn"].as_str().unwrap() {
                    "profileDef" => {
                        let sp = spec_of(w, &st_["spec"])?;
                        json!({"id": st::profile_def(w, &sp)?})
                    }
                    "typeFor" => {
                        let sp = if st_["spec"].is_null() { None } else { Some(spec_of(w, &st_["spec"])?) };
                        let mat = st_.get("material").map(s);
                        let t =
                            st::type_for_spec(w, &s(&st_["cls"]), &s(&st_["predefined"]), &s(&st_["name"]), sp.as_ref(), mat.as_deref())?;
                        json!({"id": t.id, "set": t.set})
                    }
                    "setTyping" => {
                        let id = col_at(w, st_["col"].as_u64().unwrap() as usize).id.unwrap();
                        let sp = if st_["spec"].is_null() { None } else { Some(spec_of(w, &st_["spec"])?) };
                        let card = st_.get("cardinal").map_or(5.0, n);
                        st::set_typing_spec(
                            w,
                            id,
                            &s(&st_["cls"]),
                            &s(&st_["predefined"]),
                            &s(&st_["name"]),
                            sp.as_ref(),
                            &st_.get("material").map_or(String::new(), s),
                            card,
                        )?;
                        json!({})
                    }
                    "setWeight" => {
                        let id = col_at(w, st_["col"].as_u64().unwrap() as usize).id.unwrap();
                        st::set_weight(w, id, &s(&st_["qto"]), n(&st_["kg"]))?;
                        json!({})
                    }
                    "writeColumn" => {
                        let mut c = match st_.get("col") {
                            Some(i) => col_at(w, i.as_u64().unwrap() as usize),
                            None => mc::Column {
                                storey: Some(lv(st_["lv"].as_u64().unwrap_or(0))),
                                at: [100.0, 200.0],
                                ..mc::Column::default()
                            },
                        };
                        let ov = &st_["over"];
                        if ov.as_object().is_some_and(|o| o.contains_key("storey")) {
                            c.storey = None;
                        }
                        let ch = change_of(ov, w);
                        c = c.with(&ch);
                        if st_.get("fresh").is_some() {
                            c.id = None;
                        }
                        json!({"id": mc::write_column(w, &c)?})
                    }
                    "remake" => {
                        let c = col_at(w, st_["col"].as_u64().unwrap() as usize);
                        let ch = change_of(&st_["over"], w);
                        json!({"id": mc::remake_column(w, &c.with(&ch))?})
                    }
                    "raise" => {
                        let c = col_at(w, st_["col"].as_u64().unwrap() as usize);
                        json!({"id": mc::raise_column_in(w, &c, n(&st_["dz"]))?})
                    }
                    "copy" => {
                        let c = col_at(w, st_["col"].as_u64().unwrap() as usize);
                        json!({"id": mc::copy_column(w, &c, n(&st_["dx"]), n(&st_["dy"]), st_.get("guid").and_then(J::as_str))?})
                    }
                    "place" => {
                        let ch = change_of(&st_["spec"], w);
                        let pts: Vec<[f64; 2]> = st_["spec"]["points"].as_array().unwrap().iter().map(|p| [n(&p[0]), n(&p[1])]).collect();
                        let g = s(&info["levels"][st_["lv"].as_u64().unwrap_or(0) as usize]["guid"]);
                        let r = mc::place_columns_in(w, &g, &ch, &pts, None)?;
                        json!({"id": r.id, "ids": r.ids, "n": r.made.len()})
                    }
                    "change" => {
                        let g = guid_at(w, st_["col"].as_u64().unwrap() as usize);
                        let ch = change_of(&st_["ch"], w);
                        let id = mc::change_column_in(w, &g, &ch)?;
                        json!({"id": id, "ids": [id]})
                    }
                    "remove" => {
                        let gs: Vec<String> =
                            st_["cols"].as_array().unwrap().iter().map(|i| guid_at(w, i.as_u64().unwrap() as usize)).collect();
                        mc::remove_columns_in(w, &gs)?;
                        json!({})
                    }
                    "sync" => json!({"n": mc::sync_columns(w, st_.get("lv").map(|i| lv(i.as_u64().unwrap())))?}),
                    "ground" => json!({"n": mc::rebuild_columns_on_ground(w)?}),
                    "show" => {
                        let gs: Vec<String> =
                            st_["cols"].as_array().unwrap().iter().map(|i| guid_at(w, i.as_u64().unwrap() as usize)).collect();
                        let (id, ids) = mc::set_column_show_in(w, &gs, &show_of(&st_["ch"]))?;
                        json!({"id": id, "ids": ids})
                    }
                    "typeShow" => json!({"id": mc::set_column_type_show_in(w, &s(&st_["name"]), &show_of(&st_["ch"]))?}),
                    other => panic!("{other}"),
                };
                out.push(r);
            }
            Ok(json!({"steps": out}))
        });
    }
}
