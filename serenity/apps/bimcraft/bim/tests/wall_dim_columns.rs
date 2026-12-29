//! The COLUMN paths of wall-dimensions.js / wall-dim-holds.js 0.17 through model_columns.rs (draw/column_host.rs `ModelColumns`): a dimension
//! that names a column, its lock, `setPairValue` moving a column (`remakeColumn`) and the chains held equal through columns. Each scenario runs its
//! steps as ONE change on a copy of the `open` base model and compares what every step returned or threw and every line that changed with the
//! record the JavaScript (BimCraft 0.17.0) made. Expected values come from the JavaScript, in data/wall_dim_columns_oracle.json:
//!   node tests/wall_dim_columns_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::column_host::ModelColumns;
use cc_bim::draw::model_columns::{ColumnChange, place_columns_in, read_columns};
use cc_bim::draw::model_grids::{GridHooks, change_grid_axis_in, place_grid};
use cc_bim::draw::openings17::{NewOpening17, add_opening, read_openings};
use cc_bim::draw::wall_dim_holds::{self as dh, Env};
use cc_bim::draw::wall_dim_refs::plain_pair;
use cc_bim::draw::wall_dimensions::{self as dm, WallDim};
use cc_bim::draw::wall_model::read_model_walls;
use cc_bim::draw::wall_ops::{Ctx, PlainHost};
use cc_bim::draw::wall_square::{Mv, Plan};
use cc_bim::draw::wall_tools::{self as wt, DrawPath};
use cc_bim::draw::wall_write::{self as ww, Hooks, UpdateOpts};
use cc_bim::draw::walls_draw::Path;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, run_op};
use serde_json::{Map, Value as J, json};

/// The 0.17.0 catalog keys the overlay carries (the crate's own catalog is the 0.16 one).
const MISSING: [(&str, &str); 0] = [];
fn text_of(e: &JsErr) -> String {
    MISSING.iter().find(|(k, _)| *k == e.0).map_or_else(|| e.0.clone(), |(_, t)| (*t).to_string())
}
fn num(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn v2(v: &J) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}
fn strv(v: &J) -> Option<String> {
    v.as_str().map(str::to_string)
}
/// JS `resolve(x, i, res)`: a wall index, a step's result (`{ from, path }`) or text as it is.
fn resolve(x: &J, guids: &[String], res: &[J]) -> J {
    if let Some(k) = x.as_u64() {
        return guids.get(k as usize).map_or(J::Null, |g| json!(g));
    }
    if let Some(from) = x.get("from").and_then(J::as_u64) {
        let mut v = res.get(from as usize).map_or(J::Null, |r| r["ok"].clone());
        for p in x["path"].as_array().into_iter().flatten() {
            v = match p {
                J::Number(n) => v.get(n.as_u64().unwrap_or(0) as usize).cloned().unwrap_or(J::Null),
                J::String(s) => v.get(s).cloned().unwrap_or(J::Null),
                _ => J::Null,
            };
        }
        return v;
    }
    x.clone()
}
fn changes(c: &J) -> ww::WallChanges {
    let mut o = ww::WallChanges::default();
    if c.get("a").is_some() {
        o.a = Some(c["a"].as_array().unwrap().iter().map(num).collect());
    }
    if c.get("b").is_some() {
        o.b = Some(c["b"].as_array().unwrap().iter().map(num).collect());
    }
    if let Some(t) = c.get("taper") {
        let raw = |k: &str| match t.get(k) {
            None | Some(J::Null) => cc_bim::draw::wall_taper::RawNum { nullish: true, n: f64::NAN },
            Some(v) => cc_bim::draw::wall_taper::RawNum { nullish: false, n: f(v) },
        };
        o.taper = ww::TaperChange::Set { ts: raw("ts"), te: raw("te"), fix: strv(&t["fix"]) };
    }
    o
}
fn dim_row(d: &WallDim) -> J {
    let g = |k: &str| d.spec.get(k).cloned().unwrap_or(J::Null);
    let geometry = if d.issue.is_some() && d.raw.is_none() { J::Null } else { json!(d.geometry) };
    let view = if d.issue.is_some() { d.view.as_ref().map_or(J::Null, |v| json!(v)) } else { g("view") };
    json!({ "guid": d.guid, "storey": d.storey, "geometry": geometry, "issue": d.issue, "refs": g("refs"), "axis": g("axis"), "offset": g("offset"), "view": view, "units": g("units") })
}
fn round_trip(v: &J) -> J {
    v.clone()
}
fn plan_list(p: &Plan) -> J {
    J::Array(p.items.iter().map(|(g, m)| json!([g, [m.a[0], m.a[1]], [m.b[0], m.b[1]]])).collect())
}

fn step(w: &mut W<'_>, s: &J, guids: &[String], levels: &[String], res: &[J]) -> Result<J, JsErr> {
    let g = |x: &J| resolve(x, guids, res);
    let gs = |x: &J| g(x).as_str().unwrap_or("").to_string();
    let lv = |x: &J| levels.get(x.as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default();
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
    let mut cols = ModelColumns;
    let mut env = Env { ctx: &mut ctx, cols: &mut cols };
    let map_refs = |rs: &J| -> J {
        J::Array(
            rs.as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let mut o = r.as_object().cloned().unwrap_or_default();
                    for k in ["wall", "opening", "column"] {
                        if let Some(v) = r.get(k) {
                            o.insert(k.to_string(), g(v));
                        }
                    }
                    J::Object(o)
                })
                .collect(),
        )
    };
    match s["fn"].as_str().unwrap_or("") {
        "saveDim" => {
            let mut input = s["input"].as_object().cloned().unwrap();
            input.insert("refs".into(), map_refs(&s["input"]["refs"]));
            input.insert("level".into(), json!(lv(&s["input"]["level"])));
            if let Some(v) = s["input"].get("guid") {
                input.insert("guid".into(), g(v));
            }
            let r = dm::save_wall_dimension_in(w, env.cols, &J::Object(input))?;
            Ok(json!({ "id": r.id, "guid": r.guid }))
        }
        "placeCols" => {
            let storey = levels[s["storey"].as_u64().unwrap_or(0) as usize].clone();
            let sp = &s["spec"];
            let ch = ColumnChange {
                shape: sp["shape"].as_str().map(str::to_string),
                width: sp.get("width").map(f),
                depth: sp.get("depth").map(f),
                angle: sp.get("angle").map(f),
                height: sp.get("height").map(f),
                base_offset: sp.get("baseOffset").map(f),
                ..Default::default()
            };
            let pts: Vec<[f64; 2]> = s["points"].as_array().unwrap().iter().map(v2).collect();
            let r = place_columns_in(w, &storey, &ch, &pts, None)?;
            let guids: Vec<J> = r.made.iter().map(|(g, _)| json!(g)).collect();
            Ok(json!({ "n": r.ids.len(), "guids": guids }))
        }
        "cols" => {
            let st = s.get("storey").and_then(J::as_u64).and_then(|k| w.by_guid(&levels[k as usize]).ok().flatten());
            Ok(J::Array(
                read_columns(w, st)?
                    .iter()
                    .map(|c| json!({ "guid": c.guid, "at": c.at, "shape": c.shape, "width": c.width, "depth": c.depth, "angle": c.angle, "height": c.height, "baseOffset": c.base_offset, "topOffset": c.top_offset, "topLevel": c.top_level, "material": c.material, "section": c.section }))
                    .collect(),
            ))
        }
        "readDims" => Ok(J::Array(dm::read_wall_dimensions(w)?.iter().map(dim_row).collect())),
        "sync" => {
            dm::sync_wall_dimensions(w, env.cols)?;
            Ok(J::Null)
        }
        "addHold" => {
            let id = format!("h-{}", w.guid().val_str().unwrap_or_default());
            let mut spec = s["spec"].clone();
            if let Some(v) = s["spec"].get("wall") {
                spec["wall"] = g(v);
            }
            if let Some(v) = s["spec"]["to"].get("wall") {
                spec["to"]["wall"] = g(v);
            }
            if let Some(v) = s["spec"].get("dim") {
                spec["dim"] = g(v);
            }
            wt::add_hold_in(w, &mut env, &spec, &id)
        }
        "makeEqual" => {
            let id = format!("h-{}", w.guid().val_str().unwrap_or_default());
            let dims: Vec<String> = s["dims"].as_array().unwrap().iter().map(&gs).collect();
            wt::make_equal_in(w, &mut env, &dims, &id)
        }
        "setEqShow" => {
            wt::set_eq_show_in(w, &gs(&s["hold"]), s["show"].as_str().unwrap_or(""))?;
            Ok(J::Null)
        }
        "removeHolds" => {
            let ids: Vec<String> = s["ids"].as_array().unwrap().iter().map(&gs).collect();
            wt::remove_holds_in(w, &mut env, &ids)?;
            Ok(J::Null)
        }
        "readHolds" => Ok(J::Array(wt::read_holds(w)?)),
        "holdPlan" => {
            let before = read_model_walls(w, None)?;
            let mut plan = Plan::default();
            for m in s["moves"].as_array().unwrap() {
                plan.set(&gs(&m["wall"]), Mv { a: v2(&m["a"]), b: v2(&m["b"]) });
            }
            let driven: Vec<String> = s["driven"].as_array().unwrap().iter().map(&gs).collect();
            Ok(plan_list(&wt::hold_plan(w, &mut env, &before, &plan, &driven)?))
        }
        "updateWall" => {
            let carry = s["carry"].as_bool().unwrap_or(false);
            Ok(json!(ww::update_wall(w, &gs(&s["wall"]), &changes(&s["changes"]), &UpdateOpts { carry_joined: carry, previous_type: None }, None)?))
        }
        "placeGrid" => {
            let st = s["storey"].as_u64().map(|k| levels[k as usize].clone());
            let r = place_grid(w, st.as_deref(), s["axes"].as_array().unwrap())?;
            Ok(json!({ "id": r.id }))
        }
        "changeGridAxis" => {
            let mut c = s["c"].clone();
            if let Some(k) = s["storey"].as_u64() {
                c["storey"] = json!(levels[k as usize]);
            }
            let tag = s["tag"].as_str().unwrap_or("").to_string();
            let mut after = |w: &mut W<'_>, t: &str, n: &str| -> Result<(), JsErr> {
                let mut host2 = PlainHost;
                let mut ctx2 = Ctx { wall: Hooks::default(), host: &mut host2, starter_lod: None };
                let mut cols2 = ModelColumns;
                let mut env2 = Env { ctx: &mut ctx2, cols: &mut cols2 };
                wt::after_grid_move(w, &mut env2, t, n).map(|_| ())
            };
            let mut hooks = GridHooks { after_move: Some(&mut after), ..Default::default() };
            let r = change_grid_axis_in(w, &tag, &c, &mut hooks)?;
            Ok(json!({ "id": r.id }))
        }
        "afterGridRemove" => {
            let tags: Vec<String> = s["tags"].as_array().unwrap().iter().map(|t| t.as_str().unwrap_or("").to_string()).collect();
            wt::after_grid_remove(w, &tags)?;
            Ok(J::Null)
        }
        "keepDimHolds" => {
            dh::keep_dim_holds(w, &mut env)?;
            Ok(J::Null)
        }
        "setPairValue" => Ok(json!({ "id": dh::set_pair_value_in(w, &mut env, &gs(&s["dim"]), num(&s["value"]))? })),
        "followOf" => {
            let guid = gs(&s["dim"]);
            let dims = dm::read_wall_dimensions(w)?;
            let d = dims.iter().find(|x| x.guid.as_deref() == Some(guid.as_str())).cloned().ok_or_else(|| JsErr("Cannot read properties of undefined (reading 'refs')".into()))?;
            let walls = read_model_walls(w, None)?;
            let ctx = dh::dim_context(w, d.storey, &walls, env.cols)?;
            let _ = plain_pair(&J::Null);
            Ok(match dh::follow_of(w, &d, &walls, &ctx) {
                cc_bim::draw::walls_hold::PairFollow::Follow(i) => json!({ "follow": i }),
                cc_bim::draw::walls_hold::PairFollow::Err(e) => json!({ "err": e }),
            })
        }
        "split" => {
            let mut fresh = |w: &mut W<'_>, _i: usize| w.guid().val_str().unwrap_or_default();
            let (_, out) = wt::split_wall_in(w, &mut env, &gs(&s["wall"]), s["s"].as_f64(), s.get("point").filter(|p| p.is_array()).map(v2), s["gap"].as_f64().unwrap_or(0.0), s["free"].as_bool().unwrap_or(false), &mut fresh)?;
            Ok(json!({ "parts": out.iter().map(|x| x.guid.clone()).collect::<Vec<_>>() }))
        }
        "deleteSeg" => {
            let mut fresh = |w: &mut W<'_>, _i: usize| w.guid().val_str().unwrap_or_default();
            let out = wt::delete_wall_segment_in(w, &mut env, &gs(&s["wall"]), num(&s["s0"]), num(&s["s1"]), &mut fresh)?;
            let mut ids = Vec::new();
            for x in &out {
                ids.push(w.by_guid(&x.guid)?);
            }
            Ok(json!({ "ids": ids }))
        }
        "rejoin" => Ok(json!({ "id": wt::rejoin_walls_in(w, &mut env, &gs(&s["a"]), &gs(&s["b"]))? })),
        "drawPath" => {
            let i = &s["input"];
            let p = &i["path"];
            let path = Path {
                points: p["points"].as_array().unwrap().iter().map(v2).collect(),
                bulges: p["bulges"].as_array().unwrap().iter().map(num).collect(),
                closed: p["closed"].as_bool().unwrap_or(false),
                smooth: p["smooth"].as_bool().unwrap_or(false),
            };
            let d = DrawPath {
                storey: lv(&i["storey"]),
                path,
                type_key: i["typeKey"].as_str().unwrap_or("").to_string(),
                reference: i["reference"].as_str().unwrap_or("").to_string(),
                side: strv(&i["side"]),
                join_off: i["joinOff"].as_bool().unwrap_or(false),
                base_offset: i["baseOffset"].as_f64().unwrap_or(0.0),
                top_level: i["topLevel"].as_str().unwrap_or("").to_string(),
                top_offset: i["topOffset"].as_f64().unwrap_or(0.0),
                height: i["height"].as_f64().unwrap_or(0.0),
            };
            let mut keep = Vec::new();
            let made = wt::draw_path_in(w, &mut env, &d, &mut keep)?;
            Ok(json!({ "ids": made.iter().map(|m| m.1).collect::<Vec<_>>(), "made": made.iter().map(|m| m.0.clone()).collect::<Vec<_>>() }))
        }
        "walls" => Ok(J::Array(
            read_model_walls(w, None)?
                .iter()
                .map(|x| {
                    json!({ "guid": x.base.guid, "a": x.base.a, "b": x.base.b, "bulge": if x.bulge != 0.0 && !x.bulge.is_nan() { x.bulge } else { 0.0 }, "t": x.base.t,
                        "ts": x.ts, "te": x.te, "joinOff": { "a": x.join_off.a, "b": x.join_off.b } })
                })
                .collect(),
        )),
        "openings" => {
            let walls = read_model_walls(w, None)?;
            Ok(J::Array(
                read_openings(w, None, &walls)?
                    .iter()
                    .map(|o| json!({ "guid": o.guid, "wall": o.wall_guid, "offset": o.offset, "width": o.width, "face": o.face }))
                    .collect(),
            ))
        }
        "addOpening" => {
            let sp = &s["spec"];
            let n = NewOpening17 {
                wall: gs(&sp["wall"]),
                type_key: sp["typeKey"].as_str().unwrap_or("").to_string(),
                family: String::new(),
                values: Map::new(),
                instance: Map::new(),
                size_name: None,
                offset: sp["offset"].as_f64(),
                width: sp["width"].as_f64().unwrap_or(0.0),
                height: sp["height"].as_f64().unwrap_or(0.0),
                sill: sp["sill"].as_f64(),
                hand: "a".into(),
                face: sp["face"].as_str().unwrap_or("left").to_string(),
                guid: None,
                opening_guid: None,
                detail: None,
                style: None,
                library: false,
            };
            let (_, guid, _) = add_opening(w, &n)?;
            Ok(json!({ "guid": guid }))
        }
        other => panic!("unknown step {other}"),
    }
}

fn run_file(name: &str) -> usize {
    let d = load(name);
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let base = sc["base"].as_str().unwrap();
        let info = &d["info"][base];
        let text = load("wall_write_bases_oracle.json")["info"][base]["text"].as_str().unwrap().to_string();
        let guids: Vec<String> = info["walls"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        let levels: Vec<String> = info["levels"].as_array().unwrap().iter().map(|l| l["guid"].as_str().unwrap_or("").to_string()).collect();
        let steps = sc["steps"].as_array().unwrap().clone();
        let nm = sc["name"].as_str().unwrap_or("?").to_string();
        let want = sc["op"]["result"]["results"].clone();
        run_op(text, &sc["op"], move |w| {
            let mut results: Vec<J> = Vec::new();
            for s in &steps {
                let r = match step(w, s, &guids, &levels, &results) {
                    Ok(v) => json!({ "ok": round_trip(&v) }),
                    Err(e) => json!({ "threw": text_of(&e) }),
                };
                results.push(r);
            }
            for (i, r) in results.iter().enumerate() {
                close(r, &want[i], &format!("{nm}: step {i} ({})", steps[i]["fn"]));
            }
            Ok(json!({ "results": results }))
        });
        n += 1;
    }
    n
}

#[test]
fn column_dimensions_locks_and_moves_agree_with_the_javascript() {
    assert!(run_file("wall_dim_columns_oracle.json") >= 9);
}
