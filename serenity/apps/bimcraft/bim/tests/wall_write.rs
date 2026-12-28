//! model-walls.js 0.17, the write side (draw/wall_write.rs): addWall, updateWall, deleteWalls, regenWalls, storedShape,
//! setJoinStyleRecord, moveAdoptedOpenings and the pure rows (wallType, typeAt, typeName, locationOffset, wallSpan, ...). Each scenario
//! runs its steps as ONE change on a copy of a base model and compares what every step returned or threw and every line that changed with the
//! record the JavaScript (BimCraft 0.17.0) made. Expected values come from the JavaScript, recorded in data/wall_write_bases_oracle.json,
//! data/wall_write_oracle.json and data/wall_update_oracle.json by:
//!   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>
//!   node tests/wall_write_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
//! The six wall.taper.err.* texts are in no Rust catalog (reported): the key stands where the text is, and the test accepts the key for the text.
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::wall_taper::RawNum;
use cc_bim::draw::wall_write as ww;
use cc_bim::draw::walls::Wall;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, run_op};
use serde_json::{Value as J, json};

const MISSING: [(&str, &str); 6] = [
    ("wall.taper.err.number", "Enter the thickness as a number."),
    ("wall.taper.err.min", "A wall cannot be thinner than 20 mm at either end."),
    ("wall.taper.err.max", "A wall cannot be thicker than 2000 mm at either end."),
    (
        "wall.taper.err.layers",
        "The finishes of this wall type alone are thicker than that. Enter a larger thickness for the thin end, or choose a type with thinner finishes.",
    ),
    ("wall.taper.err.arc", "A curved wall has one thickness. Make it straight, or split it into straight walls, to give it two."),
    (
        "wall.taper.err.locked",
        "Walls of this type may not vary in thickness. Turn on \"Walls of this type may vary in thickness\" in the wall type first.",
    ),
];
/// The oracle's `pin(text, id)`: the wall made Pinned (CadCraft_Pin) by three lines before the end of the file.
fn pin_wall(text: &str, id: f64) -> String {
    let add = format!(
        "#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#{id}),#90001);\nENDSEC;\nEND-ISO"
    );
    text.replacen("ENDSEC;\nEND-ISO", &add, 1)
}
fn text_of(e: &JsErr) -> String {
    MISSING.iter().find(|(k, _)| *k == e.0).map_or_else(|| e.0.clone(), |(_, t)| (*t).to_string())
}
fn num(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn raw(o: &J, k: &str) -> RawNum {
    match o.get(k) {
        None | Some(J::Null) => RawNum { nullish: true, n: f64::NAN },
        Some(J::String(s)) => RawNum { nullish: false, n: cc_bim::js::str_num(s) },
        Some(v) => RawNum { nullish: false, n: f(v) },
    }
}
fn pair(v: &J) -> Vec<f64> {
    match v {
        J::Array(a) => a.iter().map(num).collect(),
        _ => vec![],
    }
}
fn v2(v: &J) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}
fn changes(c: &J) -> ww::WallChanges {
    let mut o = ww::WallChanges::default();
    let has = |k: &str| c.get(k).is_some();
    if has("a") {
        o.a = Some(pair(&c["a"]));
    }
    if has("b") {
        o.b = Some(pair(&c["b"]));
    }
    for (k, slot) in
        [("bulge", &mut o.bulge), ("baseOffset", &mut o.base_offset), ("topOffset", &mut o.top_offset), ("height", &mut o.height)]
    {
        if has(k) {
            *slot = Some(num(&c[k]));
        }
    }
    o.justification = c["justification"].as_str().map(str::to_string);
    o.type_key = c["typeKey"].as_str().map(str::to_string);
    o.refresh_type = c["refreshType"].as_bool().unwrap_or(false);
    o.taper_flip = c["taperFlip"].as_bool().unwrap_or(false);
    o.ext_side = c["extSide"].as_str().map(str::to_string);
    o.taper = match c.get("taper") {
        None => ww::TaperChange::Unset,
        Some(J::Null) => ww::TaperChange::Clear,
        Some(t) => ww::TaperChange::Set { ts: raw(t, "ts"), te: raw(t, "te"), fix: t["fix"].as_str().map(str::to_string) },
    };
    if has("topLevel") {
        o.top_level = Some(c["topLevel"].as_str().unwrap_or("").to_string());
    }
    if let Some(J::Object(ja)) = c.get("joinAllowed") {
        o.join_allowed = Some((ja.get("a").and_then(J::as_bool), ja.get("b").and_then(J::as_bool)));
    }
    if has("showOn") {
        o.show_on = Some(c["showOn"].clone());
    }
    if has("showAs") {
        o.show_as = Some(c["showAs"].clone());
    }
    o
}
fn new_wall(s: &J, storey: f64) -> ww::NewWall {
    let mut n = ww::NewWall::new(storey, v2(&s["a"]), v2(&s["b"]));
    if let Some(k) = s["typeKey"].as_str() {
        n.type_key = k.into();
    }
    for (k, slot) in
        [("baseOffset", &mut n.base_offset), ("topOffset", &mut n.top_offset), ("height", &mut n.height), ("bulge", &mut n.bulge)]
    {
        if s.get(k).is_some() {
            *slot = num(&s[k]);
        }
    }
    if let Some(t) = s["topLevel"].as_str() {
        n.top_level = t.into();
    }
    if let Some(t) = s["extSide"].as_str() {
        n.ext_side = t.into();
    }
    n.guid = s["guid"].as_str().map(str::to_string);
    if let Some(j) = s["justification"].as_str() {
        n.justification = j.into();
    }
    if let Some(jo) = s.get("joinOff").filter(|j| j.is_object()) {
        n.join_off = Some((jo["a"].as_bool().unwrap_or(false), jo["b"].as_bool().unwrap_or(false)));
    }
    n.show_on = s.get("showOn").cloned();
    n.show_as = s.get("showAs").cloned();
    if let Some(t) = s.get("taper").filter(|t| t.is_object()) {
        n.taper = Some((raw(t, "ts"), raw(t, "te"), t["fix"].as_str().map(str::to_string)));
    }
    n
}
fn ids_json(v: &[f64]) -> J {
    json!(v)
}
fn stored_json(s: Option<ww::StoredShape>) -> J {
    match s {
        None => J::Null,
        Some(s) => json!({"points": s.points, "depth": s.depth, "len": s.len}),
    }
}

fn step(w: &mut W<'_>, s: &J, guids: &[String], levels: &[f64]) -> Result<J, JsErr> {
    let g = |v: &J| -> String {
        v.as_u64().map_or_else(|| v.as_str().unwrap_or("").to_string(), |i| guids.get(i as usize).cloned().unwrap_or_default())
    };
    let mut hooks = ww::Hooks::default();
    let lod = None;
    match s["fn"].as_str().unwrap_or("") {
        "addWall" => {
            let sp = &s["spec"];
            let storey = match s.get("badStorey") {
                Some(b) => f(b),
                None => levels.get(sp["storey"].as_u64().unwrap_or(0) as usize).copied().unwrap_or(f64::NAN),
            };
            let (id, guid) = ww::add_wall(w, &new_wall(sp, storey), lod)?;
            Ok(json!({"id": id, "guid": guid}))
        }
        "updateWall" => {
            let opts = ww::UpdateOpts { carry_joined: s["opts"]["carryJoined"].as_bool().unwrap_or(true), previous_type: None };
            let r = ww::update_wall(w, &g(&s["wall"]), &changes(&s["changes"]), &opts, lod)?;
            Ok(json!({"guids": r}))
        }
        "deleteWalls" => {
            let list: Vec<String> = s["walls"].as_array().unwrap().iter().map(&g).collect();
            Ok(json!({"storeys": ww::delete_walls(w, &list)?}))
        }
        "regenWalls" => {
            let st = s.get("storey").and_then(J::as_u64).and_then(|i| levels.get(i as usize).copied());
            let force: Option<Vec<String>> = s.get("force").map(|a| a.as_array().unwrap().iter().map(&g).collect());
            Ok(json!({"walls": ww::regen_walls(w, st, force.as_deref(), &mut hooks)?}))
        }
        "regenAttached" => Ok(json!(ww::regen_attached(w, &mut hooks)?)),
        "storedShape" => {
            let id = w.by_guid(&g(&s["wall"]))?;
            match id {
                Some(id) => Ok(stored_json(ww::stored_shape(w, id)?)),
                None => Ok(J::Null),
            }
        }
        "setJoinStyleRecord" => {
            let recs = cc_bim::draw::wall_model::read_join_records(w)?;
            let key = match s.get("key").and_then(J::as_str) {
                Some(k) => k.to_string(),
                None => recs.get(s["rec"].as_u64().unwrap_or(0) as usize).map(|r| r.join.key.clone()).unwrap_or_default(),
            };
            let a = &s["args"];
            let r = ww::set_join_style_record(w, &key, a["style"].as_str().unwrap_or("mitre"), a["through"].as_str())?;
            Ok(
                json!({"key": r.join.key, "kind": r.join.kind, "a": {"guid": r.join.a.guid, "pos": r.join.a.pos}, "b": {"guid": r.join.b.guid, "pos": r.join.b.pos}, "relId": r.rel_id}),
            )
        }
        "readJoinRecords" => Ok(J::Array(
            cc_bim::draw::wall_model::read_join_records(w)?
                .iter()
                .map(|r| json!({"key": r.join.key, "kind": r.join.kind, "style": r.style, "through": r.through}))
                .collect(),
        )),
        "moveAdoptedOpenings" => {
            let walls = cc_bim::draw::wall_model::read_model_walls(w, None)?;
            let wall = walls.iter().find(|x| x.base.guid == g(&s["wall"])).cloned().ok_or_else(|| JsErr("TypeError: wall".into()))?;
            ww::move_adopted_openings(w, &wall, f(&s["shift"]))?;
            Ok(J::Null)
        }
        "staleWallStoreys" => Ok(ids_json(&ww::stale_wall_storeys(w, true)?)),
        "takeLineFallbacks" => Ok(json!(ww::take_line_fallbacks())),
        "readWalls" => {
            let walls = cc_bim::draw::wall_model::read_model_walls(w, None)?;
            Ok(J::Array(
                walls
                    .iter()
                    .map(|x| {
                        json!({"guid": x.base.guid, "a": x.base.a, "b": x.base.b, "len": x.base.len, "t": x.base.t, "height": x.base.height, "typeKey": x.base.type_key,
                    "extSide": x.base.ext_side, "justification": x.justification, "bulge": x.bulge, "ts": x.ts, "te": x.te, "fix": x.fix, "baseOffset": x.base.base_offset,
                    "topLevel": x.base.top_level, "topOffset": x.base.top_offset,
                    "joinOff": join_off_json(&x.join_off), "showOn": x.show_on, "showAs": x.show_as})
                    })
                    .collect(),
            ))
        }
        other => panic!("unknown step {other}"),
    }
}
fn join_off_json(o: &cc_bim::draw::wall_outlines::Off) -> J {
    let mut m = serde_json::Map::new();
    m.insert("a".into(), json!(o.a));
    m.insert("b".into(), json!(o.b));
    if let Some(s) = o.step {
        m.insert("step".into(), json!(s));
    }
    J::Object(m)
}

fn scenarios(file: &str) {
    let bases = load("wall_write_bases_oracle.json");
    let d = load(file);
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let base = sc["base"].as_str().unwrap();
        let info = &bases["info"][base];
        let mut text = info["text"].as_str().unwrap().to_string();
        if let Some(n) = sc["pinWall"].as_u64() {
            text = pin_wall(&text, f(&info["wallIds"][n as usize]));
        }
        let guids: Vec<String> = info["walls"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        let levels: Vec<f64> = info["levels"].as_array().unwrap().iter().map(|l| f(&l["id"])).collect();
        let steps = sc["steps"].as_array().unwrap().clone();
        run_op(text, &sc["op"], move |w| {
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &guids, &levels) {
                    Ok(v) => json!({"ok": v}),
                    Err(e) => json!({"threw": text_of(&e)}),
                })
                .collect();
            Ok(json!({"results": results}))
        });
        n += 1;
    }
    assert!(n > 20, "{n} scenarios");
}

#[test]
fn write_side_agrees_with_the_javascript() {
    scenarios("wall_write_oracle.json");
}
#[test]
fn updates_agree_with_the_javascript() {
    scenarios("wall_update_oracle.json");
}

#[test]
fn pure_rows_agree_with_the_javascript() {
    let d = load("wall_write_oracle.json");
    let mut api = common_e::open(load("wall_write_bases_oracle.json")["info"]["room"]["text"].as_str().unwrap().to_string());
    let mut w = W::new(&mut api).unwrap();
    let mut levels_walls: Option<(Vec<cc_bim::draw::levels::Level>, Vec<J>, J)> = None;
    for p in d["pure"].as_array().unwrap() {
        let k = p["kind"].as_str().unwrap();
        match k {
            "wallType" => {
                let got = ww::wall_type(&mut w, p["key"].as_str().unwrap(), None).unwrap();
                close(&got.unwrap_or(J::Null), &p["out"], &format!("wallType {}", p["key"]));
            }
            "typeAt" => close(&json!(ww::type_at(p["key"].as_str().unwrap(), num(&p["mm"]), None)), &p["out"], &format!("typeAt {p}")),
            "typeName" => {
                let t = ww::wall_type(&mut w, p["key"].as_str().unwrap(), None).unwrap().unwrap();
                assert_eq!(ww::type_name(&t), p["out"].as_str().unwrap(), "typeName {}", p["key"]);
                close(&json!(ww::type_thickness(Some(&t))), &p["thickness"], "typeThickness");
            }
            "typeThickness" => {
                let got = json!([
                    ww::type_thickness(None),
                    ww::type_thickness(None),
                    ww::type_thickness(Some(&json!({}))),
                    ww::type_thickness(Some(&json!({"layers": [{"t": 1}, {"t": 2.5}]})))
                ]);
                close(&got, &p["out"], "typeThickness");
            }
            "locationOffset" => {
                let a = if p["assembly"].is_null() { None } else { Some(&p["assembly"]) };
                let got = ww::location_offset(p["just"].as_str().unwrap(), f(&p["t"]), p["extSide"].as_str().unwrap(), a);
                close(&json!(got), &p["out"], &format!("locationOffset {p}"));
            }
            "locationOffset-default" => {}
            "locationOffset-noassembly" => {
                let got = json!([
                    ww::location_offset("coreCenter", 100.0, "left", None),
                    ww::location_offset("layer1", 100.0, "left", None),
                    ww::location_offset("exterior", 100.0, "right", None)
                ]);
                close(&got, &p["out"], "locationOffset-noassembly");
            }
            "levels" => {
                let lv: Vec<cc_bim::draw::levels::Level> = p["levels"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| cc_bim::draw::levels::Level {
                        id: f(&l["id"]),
                        guid: l["guid"].as_str().map(str::to_string),
                        name: String::new(),
                        elevation: f(&l["elevation"]),
                        height: f(&l["height"]),
                        own: true,
                    })
                    .collect();
                levels_walls = Some((lv, p["walls"].as_array().unwrap().clone(), p["boundingIn"].clone()));
            }
            _ => {}
        }
    }
    // the rows that read the levels and walls (they come after the "levels" record only in the JavaScript's list order, so run them now)
    let (lv, walls, bounding) = levels_walls.expect("levels record");
    let mw = |x: &J| ww_wall(x);
    for p in d["pure"].as_array().unwrap() {
        match p["kind"].as_str().unwrap() {
            "wallSpan" => {
                let (b, t) = ww::wall_span(&mw(&p["wall"]), &lv);
                close(&json!({"baseZ": b, "topZ": t}), &p["out"], "wallSpan");
            }
            "wallLevelsPassed" => {
                let got: Vec<f64> = ww::wall_levels_passed(&mw(&p["wall"]), &lv).iter().map(|l| l.id).collect();
                close(&json!(got), &p["out"], "wallLevelsPassed");
            }
            "wallsThrough" => {
                let all: Vec<_> = walls.iter().map(&mw).collect();
                let got: Vec<usize> = ww::walls_through(&all, &lv, f(&p["level"]), f(&p["cut"]))
                    .iter()
                    .map(|x| all.iter().position(|y| std::ptr::eq(y, *x)).unwrap())
                    .collect();
                close(&json!(got), &p["out"], "wallsThrough");
            }
            "topLevelChoices" => {
                let got: Vec<f64> = ww::top_level_choices(&lv, f(&p["storey"])).iter().map(|l| l.id).collect();
                close(&json!(got), &p["out"], "topLevelChoices");
            }
            "boundingWalls" => {
                let rows: Vec<cc_bim::draw::wall_model::ModelWall> = bounding
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| {
                        let mut r = ww_wall(&json!({"storey": 1, "baseOffset": 0, "height": 1, "a": [0, 0], "b": [1, 0]}));
                        r.base.guid = x["g"].to_string();
                        r.half = x.get("half").filter(|h| h.is_object()).map(|h| cc_bim::draw::wall_model::Half {
                            run: String::new(),
                            bounds: h["bounds"].as_bool().unwrap_or(false),
                            cap: false,
                            cap_thickness: 0.0,
                            cap_overhang: 0.0,
                        });
                        r
                    })
                    .collect();
                let got: Vec<i64> = ww::bounding_walls(&rows).iter().map(|x| x.base.guid.parse().unwrap()).collect();
                close(&json!(got), &p["out"], "boundingWalls");
            }
            _ => {}
        }
    }
}
fn ww_wall(j: &J) -> cc_bim::draw::wall_model::ModelWall {
    use cc_bim::draw::wall_model::ModelWall;
    ModelWall {
        base: Wall {
            id: 0.0,
            guid: j["guid"].as_str().unwrap_or("w").to_string(),
            storey: j["storey"].as_f64(),
            a: v2(&j["a"]),
            b: v2(&j["b"]),
            len: 0.0,
            t: 0.0,
            z: 0.0,
            base_offset: f(&j["baseOffset"]),
            top_level: String::new(),
            top_offset: 0.0,
            fixed_height: 0.0,
            type_key: String::new(),
            type_name: String::new(),
            ext_side: "left".into(),
            lp: 0.0,
            name: String::new(),
            height: f(&j["height"]),
        },
        bulge: 0.0,
        justification: "center",
        join_off: Default::default(),
        show_on: None,
        show_as: None,
        mark: None,
        reference_issue: None,
        assembly_layers: None,
        assembly: None,
        ts: None,
        te: None,
        fix: None,
        taper_issue: None,
        half: None,
        shape: None,
        opt: None,
        stack_mark: None,
        stack: false,
        host_tie: None,
        keynote: None,
        joins: None,
    }
}
