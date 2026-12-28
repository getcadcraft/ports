//! model-ops.js 0.17, the wall part (draw/wall_ops.rs): settle, afterOpenings, regenAll, afterWallMove, rejoinAssemblyCorners,
//! saveWallAssembly, drawWalls, changeWall, changeWalls. Each scenario runs its steps as ONE change on a copy of a base model and compares what
//! every step returned or threw and every line that changed with the record the JavaScript (BimCraft 0.17.0) made; the JavaScript steps are the
//! bodies of the ops WITHOUT the follow-ups `op` runs afterwards (not ported; see wall_ops.rs). Expected values come from the JavaScript, in
//! data/wall_ops_oracle.json and data/wall_write_bases_oracle.json:
//!   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>
//!   node tests/wall_ops_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::wall_ops::{self as wo, Ctx, PlainHost, Seg};
use cc_bim::draw::wall_taper::RawNum;
use cc_bim::draw::wall_write::{self as ww, Hooks, UpdateOpts};
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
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

fn ids(v: &[f64]) -> J {
    json!(v)
}

fn step(w: &mut W<'_>, s: &J, guids: &[String], levels: &[(f64, Option<String>)]) -> Result<J, JsErr> {
    let g = |v: &J| -> String {
        v.as_u64().map_or_else(|| v.as_str().unwrap_or("").to_string(), |i| guids.get(i as usize).cloned().unwrap_or_default())
    };
    let st = |v: &J| -> Option<f64> { levels.get(v.as_u64().unwrap_or(0) as usize).map(|l| l.0) };
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
    let ctx = &mut ctx;
    match s["fn"].as_str().unwrap_or("") {
        "settle" => {
            let storeys: Vec<Option<f64>> = s["storeys"].as_array().unwrap().iter().map(&st).collect();
            let force: Option<Vec<String>> = s.get("force").map(|a| a.as_array().unwrap().iter().map(&g).collect());
            wo::settle(w, ctx, &storeys, force.as_deref())?;
            Ok(J::Null)
        }
        "afterOpenings" => {
            let list: Vec<String> = s["walls"].as_array().unwrap().iter().map(&g).collect();
            wo::after_openings(w, ctx, &list)?;
            Ok(J::Null)
        }
        "regenAll" => Ok(json!(wo::regen_all(w, ctx)?)),
        "rejoin" => {
            let before = cc_bim::draw::wall_model::read_model_walls(w, None)?;
            for u in s["pre"].as_array().into_iter().flatten() {
                let opts = UpdateOpts { carry_joined: u["opts"]["carryJoined"].as_bool().unwrap_or(true), previous_type: None };
                ww::update_wall(w, &g(&u["wall"]), &changes(&u["changes"]), &opts, None)?;
            }
            let changed: Vec<String> = s["changed"].as_array().unwrap().iter().map(&g).collect();
            Ok(json!(wo::rejoin_assembly_corners(w, ctx, &before, &changed)?))
        }
        "changeWall" => {
            let opts = UpdateOpts { carry_joined: s["opts"]["carryJoined"].as_bool().unwrap_or(true), previous_type: None };
            let id = step_change_wall(w, ctx, &g(&s["wall"]), &changes(&s["changes"]), &opts)?;
            Ok(json!({"id": id}))
        }
        "changeWalls" => {
            let list: Vec<String> = s["walls"].as_array().unwrap().iter().map(&g).collect();
            let ids_ = wo::change_walls_inner(w, ctx, &list, &changes(&s["changes"]))?;
            Ok(json!({"ids": ids_.0, "skipped": ids_.1}))
        }
        "drawWalls" => {
            let level = levels.get(s["storey"].as_u64().unwrap_or(0) as usize).and_then(|l| l.1.clone()).unwrap_or_default();
            let segs: Vec<Seg> = s["segs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| Seg {
                    a: v2(&x["a"]),
                    b: v2(&x["b"]),
                    type_key: x["typeKey"].as_str().map(str::to_string),
                    ext_side: x["extSide"].as_str().map(str::to_string),
                    guid: x["guid"].as_str().map(str::to_string),
                    bulge: x["bulge"].as_f64().unwrap_or(0.0),
                    justification: x["justification"].as_str().map(str::to_string),
                })
                .collect();
            let mut proto = ww::NewWall::new(0.0, [0.0, 0.0], [0.0, 0.0]);
            proto.type_key = s["typeKey"].as_str().unwrap_or("").to_string();
            proto.base_offset = s["baseOffset"].as_f64().unwrap_or(0.0);
            proto.top_offset = s["topOffset"].as_f64().unwrap_or(0.0);
            proto.height = s["height"].as_f64().unwrap_or(0.0);
            proto.top_level = s["topLevel"].as_str().unwrap_or("").to_string();
            proto.ext_side = s["extSide"].as_str().unwrap_or("left").to_string();
            let made = wo::draw_walls_inner(w, ctx, &level, &segs, &proto)?;
            Ok(json!({"ids": made.iter().map(|m| m.1).collect::<Vec<_>>()}))
        }
        "saveWallAssembly" => {
            let assign: Vec<String> = s["assign"].as_array().into_iter().flatten().map(&g).collect();
            let r = wo::save_wall_assembly_inner(w, ctx, &s["input"], &assign)?;
            Ok(json!({"id": r.id, "ids": r.ids, "typeId": r.type_id}))
        }
        other => panic!("unknown step {other}"),
    }
}
fn step_change_wall(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, ch: &ww::WallChanges, opts: &UpdateOpts) -> Result<Option<f64>, JsErr> {
    wo::change_wall_inner(w, ctx, guid, ch, opts, None)
}

#[test]
fn wall_ops_agree_with_the_javascript() {
    let bases = load("wall_write_bases_oracle.json");
    let d = load("wall_ops_oracle.json");
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let base = sc["base"].as_str().unwrap();
        let info = &bases["info"][base];
        let mut text = info["text"].as_str().unwrap().to_string();
        if let Some(k) = sc["pinWall"].as_u64() {
            text = pin_wall(&text, f(&info["wallIds"][k as usize]));
        }
        let guids: Vec<String> = info["walls"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        let levels: Vec<(f64, Option<String>)> =
            info["levels"].as_array().unwrap().iter().map(|l| (f(&l["id"]), l["guid"].as_str().map(str::to_string))).collect();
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
    assert!(n > 30, "{n} scenarios");
}
