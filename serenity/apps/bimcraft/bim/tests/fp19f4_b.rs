// Oracle test for looks3d, design_options, kind_template_store (reads) and ctx_cloud_crop (model parts): looks3d.js, design-option-read.js,
// design-options.js, kind-template-store.js and cloud-crop.js of BimCraft 0.17.0. Expected values come from the JavaScript
// (node tests/fp19f4_b_oracle.mjs tests/data <bimcraft-0.17.0 folder>; the ops ran through the real `op` of model-ops.js on the model text
// that file also writes, which this test opens).
mod fp19f_common;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

use cc_bim::ctx_cloud_crop as cc;
use cc_bim::design_options as dob;
use cc_bim::draw::wall_ops::{Ctx, PlainHost};
use cc_bim::draw::wall_write::Hooks;
use cc_bim::draw::writer::W;
use cc_bim::kind_template_store as kts;
use cc_bim::looks3d as l3;
use cc_bim::wapi::{Api, P};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f4_b_oracle.json");
const MODEL: &str = include_str!("data/fp19f4_b_model.ifc");

fn strs(v: &J) -> Vec<String> {
    match v {
        J::Array(a) => a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect(),
        J::String(s) => vec![s.clone()],
        _ => Vec::new(),
    }
}
fn sets_json(v: Vec<dob::SetRow>) -> J {
    J::Array(
        v.into_iter()
            .map(|s| {
                json!({ "set": s.set, "primary": s.primary, "count": s.count,
                    "options": s.options.iter().map(|o| json!({ "name": o.name, "primary": o.primary, "count": o.count })).collect::<Vec<_>>() })
            })
            .collect(),
    )
}
fn sorted(s: HashSet<String>) -> J {
    let mut v: Vec<String> = s.into_iter().collect();
    v.sort();
    json!(v)
}
fn pset_json(w: &mut W, name: &str) -> J {
    let pj = w.ids("IFCPROJECT").first().copied().expect("project");
    match w.read_pset(pj, name).expect("pset") {
        None => J::Null,
        Some(m) => J::Object(m.into_iter().map(|(k, v)| (k, J::String(v.string()))).collect()),
    }
}
fn crop_json(c: cc::CloudCrop) -> J {
    match c {
        cc::CloudCrop::Absent => json!("undefined"),
        cc::CloudCrop::Removed => J::Null,
        cc::CloudCrop::Box(b) => b.to_json(),
    }
}
fn nums(v: &J) -> Vec<Option<f64>> {
    match v {
        J::Array(a) => a.iter().map(J::as_f64).collect(),
        J::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort_by_key(|k| k.parse::<usize>().unwrap_or(0));
            keys.into_iter().map(|k| o[k].as_f64()).collect()
        }
        _ => Vec::new(),
    }
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

#[test]
fn fp19f4_looks3d_matches_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let d = &doc["looks"];
    let bad: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let chk = |got: J, want: &J, path: String| {
        if let Err(e) = fp19f_common::same(&got, want, &path) {
            bad.borrow_mut().push(e);
        }
    };
    for (i, c) in d["clean"].as_array().expect("clean").iter().enumerate() {
        chk(json!(l3::clean_look(Some(&c[0]))), &c[1], format!("clean#{i}"));
    }
    for (i, c) in d["mood"].as_array().expect("mood").iter().enumerate() {
        chk(json!(l3::clean_mood(Some(&c[0]))), &c[1], format!("mood#{i}"));
    }
    for (i, c) in d["time"].as_array().expect("time").iter().enumerate() {
        chk(json!(l3::clean_time(Some(&c[0]))), &c[1], format!("time#{i}"));
    }
    for (i, c) in d["moodOf"].as_array().expect("moodOf").iter().enumerate() {
        chk(json!(l3::mood_of_time(f(&c[0]))), &c[1], format!("moodOf#{i}"));
    }
    for (i, c) in d["sun"].as_array().expect("sun").iter().enumerate() {
        let (el, az) = l3::sun_at(f(&c["h"]), f(&c["lat"]), f(&c["doy"]));
        chk(json!({ "elevation": el, "azimuth": az }), &c["out"], format!("sun#{i}"));
    }
    for (i, c) in d["doy"].as_array().expect("doy").iter().enumerate() {
        chk(l3::doy_of(c[0].as_str()).map_or(J::Null, |x| json!(x)), &c[1], format!("doy#{i}"));
    }
    for (i, c) in d["place"].as_array().expect("place").iter().enumerate() {
        let got = l3::place_of(Some(&c[0])).map_or(J::Null, |(lat, turn)| json!({ "lat": lat, "turn": turn }));
        chk(got, &c[1], format!("place#{i}"));
    }
    for (i, c) in d["dir"].as_array().expect("dir").iter().enumerate() {
        chk(json!(l3::sun_dir(f(&c[0]), f(&c[1]))), &c[2], format!("dir#{i}"));
    }
    for (i, c) in d["mood_light"].as_array().expect("mood_light").iter().enumerate() {
        let a = &c["a"];
        chk(l3::mood_light(f(&a[0]), f(&a[1]), f(&a[2]), f(&a[3])), &c["out"], format!("mood_light#{i}"));
    }
    for (i, c) in d["toon"].as_array().expect("toon").iter().enumerate() {
        let steps = f(&c[1]);
        chk(l3::toon_quant(c[0].as_str().unwrap_or(""), steps.trunc() as i32).map_or(J::Null, J::String), &c[2], format!("toon#{i}"));
    }
    for (i, c) in d["encode"].as_array().expect("encode").iter().enumerate() {
        chk(json!(l3::encode_look(Some(&c[0]).filter(|v| !v.is_null()))), &c[1], format!("encode#{i}"));
    }
    for (i, c) in d["decode"].as_array().expect("decode").iter().enumerate() {
        chk(l3::decode_look(c[0].as_str()).unwrap_or(J::Null), &c[1], format!("decode#{i}"));
    }
    let bad = bad.into_inner();
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn fp19f4_design_options_kind_templates_and_cloud_crop_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(MODEL.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let bad: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let chk = |got: J, want: &J, path: String| {
        if let Err(e) = fp19f_common::same(&got, want, &path) {
            bad.borrow_mut().push(e);
        }
    };
    // ---- reads
    let d = &doc["do"];
    chk(sets_json(dob::read_sets(&mut w).expect("sets")), &d["raw"], "do.raw".into());
    for (i, c) in d["choice"].as_array().expect("choice").iter().enumerate() {
        let sets = dob::read_sets(&mut w).expect("sets");
        let got: Vec<J> = dob::choice_of(&sets, Some(&c["c"])).into_iter().map(|(a, b)| json!([a, b])).collect();
        chk(J::Array(got), &c["out"], format!("do.choice#{i}"));
    }
    for (i, c) in d["clean"].as_array().expect("clean").iter().enumerate() {
        chk(dob::clean_choice(Some(&c[0])).unwrap_or(J::Null), &c[1], format!("do.clean#{i}"));
    }
    for (i, c) in d["hiddenFor"].as_array().expect("hiddenFor").iter().enumerate() {
        chk(sorted(dob::hidden_for(&mut w, Some(&c["c"])).expect("hidden")), &c["out"], format!("do.hiddenFor#{i}"));
    }
    chk(json!(dob::count_not_primary(&mut w).expect("count")), &d["notPrimary"], "do.notPrimary".into());
    chk(sorted(dob::room_walls_hidden(&mut w, Some(&json!({}))).expect("rw")), &d["roomWalls"][0], "do.roomWalls0".into());
    chk(sorted(dob::room_walls_hidden(&mut w, Some(&json!({ "Phase": "A" }))).expect("rw")), &d["roomWalls"][1], "do.roomWalls1".into());
    let g = strs(&json!(["W1aaaaaaaaaaaaaaaaaaaa", "W2aaaaaaaaaaaaaaaaaaaa", "nope"]));
    chk(json!(dob::hidden_in_model(&mut w, &g, 100000.0).expect("hidden in model")), &d["hiddenIn"], "do.hiddenIn".into());
    for (i, c) in d["itemHidden"].as_array().expect("itemHidden").iter().enumerate() {
        let gone: HashSet<String> = strs(&c[1]).into_iter().collect();
        chk(json!(dob::item_hidden(&c[0], &gone)), &c[2], format!("do.itemHidden#{i}"));
    }
    for (i, c) in d["without"].as_array().expect("without").iter().enumerate() {
        let gone: HashSet<String> = strs(&c["g"]).into_iter().collect();
        chk(dob::without_hidden(&c["m"], &gone), &c["out"], format!("do.without#{i}"));
    }
    for (i, c) in d["guidsOf"].as_array().expect("guidsOf").iter().enumerate() {
        chk(
            json!(dob::guids_of(&mut w, c[0].as_str().unwrap_or(""), c[1].as_str().unwrap_or("")).expect("guids")),
            &c[2],
            format!("do.guidsOf#{i}"),
        );
    }
    for (i, c) in d["optionOf"].as_array().expect("optionOf").iter().enumerate() {
        let got = dob::option_of(&mut w, c[0].as_str().unwrap_or(""))
            .expect("option")
            .map_or(J::Null, |m| json!({ "guid": m.guid, "set": m.set, "option": m.option }));
        chk(got, &c[1], format!("do.optionOf#{i}"));
    }
    let k = &doc["kt"];
    chk(J::Array(kts::read_kind_templates(&mut w).expect("templates")), &k["templates"], "kt.templates".into());
    let refs: Vec<J> = kts::read_template_refs(&mut w).expect("refs").into_iter().map(|(a, b)| json!([a, b])).collect();
    chk(J::Array(refs), &k["refs"], "kt.refs".into());
    for (i, c) in k["followed"].as_array().expect("followed").iter().enumerate() {
        chk(kts::followed(&mut w, c[0].as_str().unwrap_or("")).expect("followed").unwrap_or(J::Null), &c[1], format!("kt.followed#{i}"));
    }
    let all: Vec<J> = kts::followed_all(&mut w).expect("all").into_iter().map(|(a, b)| json!([a, b])).collect();
    chk(J::Array(all), &k["all"], "kt.all".into());
    let templates = kts::read_kind_templates(&mut w).expect("templates");
    let mut sets_cases = Vec::new();
    for t in &templates {
        for key in ["crop", "hand", "look", "cut", "phase", "explode", "x"] {
            sets_cases.push(json!([t["name"], key, kts::sets(Some(t), key)]));
        }
    }
    sets_cases.push(json!([null, "cut", kts::sets(None, "cut")]));
    chk(J::Array(sets_cases), &k["sets"], "kt.sets".into());
    for (i, c) in k["clean"].as_array().expect("clean").iter().enumerate() {
        chk(kts::clean_settings(c[0].as_str().unwrap_or(""), Some(&c[1])), &c[2], format!("kt.clean#{i}"));
    }
    let own = json!({ "detail": "fine", "scale": 100, "cutPriority": true, "crop": [0, 0, 5, 5], "display": { "byElement": { "a": 1 }, "byCategory": { "IfcWall": 1 } }, "phase": "result", "pale": false, "depthCue": null });
    for (i, c) in k["overlayP"].as_array().expect("overlayP").iter().enumerate() {
        let t = templates.iter().find(|t| t["name"] == c[0]);
        chk(kts::overlay_projected(&own, t), &c[1], format!("kt.overlayP#{i}"));
    }
    for (i, c) in k["overlay3"].as_array().expect("overlay3").iter().enumerate() {
        chk(kts::overlay_view3d(&c["v"], &templates), &c["out"], format!("kt.overlay3#{i}"));
    }
    // ---- cloud crop reads
    let c = &doc["cc"];
    for (i, r) in c["read"].as_array().expect("read").iter().enumerate() {
        chk(
            crop_json(cc::read_cloud_crop(&mut w, r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""))),
            &r[2],
            format!("cc.read#{i}"),
        );
    }
    for (i, r) in c["legacy"].as_array().expect("legacy").iter().enumerate() {
        chk(
            json!(cc::legacy_cloud_crop(&mut w, r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""))),
            &r[2],
            format!("cc.legacy#{i}"),
        );
    }
    for (i, r) in c["scan"].as_array().expect("scan").iter().enumerate() {
        let info = &r[0];
        let (min, max) = (get_nums(info, "min"), get_nums(info, "max"));
        let size = match &info["size"] {
            J::Number(n) => n.as_f64().unwrap_or(0.0),
            _ => 0.0,
        };
        let name = info["name"].as_str().unwrap_or("");
        let got = if info.is_null() { cc::scan_id(None) } else { cc::scan_id(Some((name, size, min.as_deref(), max.as_deref()))) };
        chk(json!(got), &r[1], format!("cc.scan#{i}"));
    }
    // ---- the ops, step by step, on this same session
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let a = &s["args"];
        let s0 = |v: &J| v.as_str().unwrap_or("").to_string();
        let got: Result<J, String> = w
            .run(|w| match s["fn"].as_str().unwrap_or("") {
                "addSet" => dob::add_set(w, &mut ctx, &s0(&a[0]), &s0(&a[1])),
                "addOption" => dob::add_option(w, &mut ctx, &s0(&a[0]), &s0(&a[1])),
                "setPrimary" => dob::set_primary(w, &mut ctx, &s0(&a[0]), &s0(&a[1])),
                "assign" => dob::assign(w, &mut ctx, &strs(&a[0]), &s0(&a[1]), &s0(&a[2])),
                "toMain" => dob::to_main(w, &mut ctx, &strs(&a[0])),
                "renameOption" => dob::rename_option(w, &mut ctx, &s0(&a[0]), &s0(&a[1]), &s0(&a[2])),
                "removeOption" => dob::remove_option(w, &mut ctx, &s0(&a[0]), &s0(&a[1])),
                "acceptPrimary" => dob::accept_primary(w, &mut ctx, &s0(&a[0])),
                "removeSet" => dob::remove_set(w, &mut ctx, &s0(&a[0])),
                "setCloudCrop" => {
                    let crop = if a[1].is_null() { None } else { Some(cc::normalize_crop(Some(&a[1]))) };
                    cc::set_cloud_crop(w, &mut ctx, &s0(&a[0]), crop.as_ref(), &s0(&a[2]))
                }
                "markMade" => {
                    dob::set_editing(Some("Second"), Some("Opt 1"));
                    let r = dob::mark_made(w, &strs(&a[0])).map(|()| J::Null);
                    dob::set_editing(None, None);
                    r
                }
                other => panic!("unknown step {other}"),
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.borrow_mut().push(format!("step#{i} {}: refused with {k}, JS {want}", s["fn"]));
                }
            }
            (Ok(v), None) => {
                if s["fn"] != "markMade" {
                    let mut got = v.clone();
                    let mut want = s["out"].clone();
                    for x in [&mut got, &mut want] {
                        if let Some(m) = x.as_object_mut() {
                            m.remove("journal");
                        }
                    }
                    if let Err(e) = fp19f_common::same(&got, &want, &format!("step#{i}.out")) {
                        bad.borrow_mut().push(e);
                    }
                }
            }
            (g, t) => bad.borrow_mut().push(format!("step#{i} {}: Rust {g:?}, JS throws {t:?}", s["fn"])),
        }
        let st = &s["state"];
        chk(sets_json(dob::read_sets(&mut w).expect("sets")), &st["sets"], format!("step#{i}.sets"));
        chk(sorted(dob::hidden_for(&mut w, Some(&json!({}))).expect("hidden")), &st["mem"], format!("step#{i}.mem"));
        chk(pset_json(&mut w, dob::SETS_PSET), &st["rows"], format!("step#{i}.rows"));
        chk(pset_json(&mut w, cc::CROP_PSET), &st["crops"], format!("step#{i}.crops"));
    }
    // ---- the edit state
    chk(json!(dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o }))), &doc["editing"][0], "editing0".into());
    let e1 = dob::set_editing(Some("S"), Some("O")).map(|(s, o)| json!({ "set": s, "option": o }));
    chk(json!(e1), &doc["editing"][1], "editing1".into());
    chk(json!(dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o }))), &doc["editing"][2], "editing2".into());
    chk(json!(dob::set_editing(Some("S"), Some("")).map(|(s, o)| json!({ "set": s, "option": o }))), &doc["editing"][3], "editing3".into());
    chk(json!(dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o }))), &doc["editing"][4], "editing4".into());
    dob::set_editing(Some("S"), Some("O"));
    dob::follow_editing("S", Some("O"), Some(("S".into(), "P".into())));
    let before = dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o }));
    dob::follow_editing("S", None, None);
    chk(json!([before, dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o }))]), &doc["editing2"], "editing_follow".into());
    dob::set_editing(Some("S"), Some("O"));
    let mut seen = Vec::new();
    let r = dob::replay_editing(Some(("T", "U")), || {
        seen.push(dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o })));
        5
    });
    let after = dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o }));
    let r2 = dob::replay_editing(None, || {
        seen.push(dob::edit_option().map(|(s, o)| json!({ "set": s, "option": o })));
        6
    });
    dob::set_editing(None, None);
    chk(json!({ "r": r, "r2": r2, "seen": seen, "after": after }), &doc["replay"], "replay".into());
    let _ = P::s("");
    let bad = bad.into_inner();
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
fn get_nums(info: &J, k: &str) -> Option<Vec<Option<f64>>> {
    let v = info.get(k)?;
    if v.is_null() { None } else { Some(nums(v)) }
}
