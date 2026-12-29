//! Rooms, floors and ceilings on models that already HAVE closed rooms (model-slabs.js 0.17 syncDerived and its writers, space-boundaries.js,
//! room-bounds.js separatorLines, model-rooms.js planLoops with room separators and the near-touch weld): the Rust (draw/slabs.rs,
//! draw/space_boundaries.rs, draw/room_bounds.rs, draw/rooms.rs) against the JavaScript of BimCraft 0.17.0. The bases are made by the release's own
//! tools; each scenario runs its steps as ONE change on a copy of one and compares what every step returned or threw and every line that changed.
//! Expected values come from the JavaScript, in data/space_sync_*_oracle.json:
//!   node tests/space_sync_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::slabs::{self, DerivedChange};
use cc_bim::draw::wall_ops::{self as wo, Ctx, PlainHost, Seg};
use cc_bim::draw::wall_write::{self as ww, Hooks, UpdateOpts};
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
use serde_json::{Value as J, json};

fn num(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn v2(v: &J) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}
fn changes(c: &J) -> ww::WallChanges {
    let mut o = ww::WallChanges::default();
    if c.get("a").is_some() {
        o.a = Some(c["a"].as_array().unwrap().iter().map(num).collect());
    }
    if c.get("b").is_some() {
        o.b = Some(c["b"].as_array().unwrap().iter().map(num).collect());
    }
    o.height = c["height"].as_f64();
    o.base_offset = c["baseOffset"].as_f64();
    o.top_offset = c["topOffset"].as_f64();
    o
}
fn r4(p: &[[f64; 2]]) -> J {
    json!(p.iter().map(|q| [(q[0] * 1e4).round() / 1e4, (q[1] * 1e4).round() / 1e4]).collect::<Vec<_>>())
}

struct Info {
    walls: Vec<String>,
    levels: Vec<(f64, Option<String>)>,
    floors: Vec<String>,
    ceilings: Vec<String>,
    roofs: Vec<String>,
    spaces: Vec<String>,
}

fn step(w: &mut W<'_>, s: &J, i: &Info) -> Result<J, JsErr> {
    let g = |v: &J| -> String {
        v.as_u64().map_or_else(|| v.as_str().unwrap_or("").to_string(), |k| i.walls.get(k as usize).cloned().unwrap_or_default())
    };
    let st = |v: &J| -> Option<f64> { i.levels.get(v.as_u64().unwrap_or(0) as usize).map(|l| l.0) };
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
    let ctx = &mut ctx;
    let seed_of = |v: &J| -> [f64; 2] { v2(v) };
    match s["fn"].as_str().unwrap_or("") {
        "settle" => {
            let storeys: Vec<Option<f64>> = s["storeys"].as_array().unwrap().iter().map(&st).collect();
            let force: Option<Vec<String>> = s.get("force").map(|a| a.as_array().unwrap().iter().map(&g).collect());
            wo::settle(w, ctx, &storeys, force.as_deref())?;
            Ok(J::Null)
        }
        "regenAll" => Ok(json!(wo::regen_all(w, ctx)?)),
        "changeWall" => {
            let opts = UpdateOpts { carry_joined: s["opts"]["carryJoined"].as_bool().unwrap_or(true), previous_type: None };
            let id = wo::change_wall_inner(w, ctx, &g(&s["wall"]), &changes(&s["changes"]), &opts, None)?;
            Ok(json!({"id": id}))
        }
        "removeWalls" => {
            let list: Vec<String> = s["walls"].as_array().unwrap().iter().map(&g).collect();
            let storeys = ww::delete_walls(w, &list)?;
            let sts: Vec<Option<f64>> = storeys.into_iter().map(Some).collect();
            wo::settle(w, ctx, &sts, None)?;
            Ok(J::Null)
        }
        "replaceWalls" => {
            let list: Vec<String> = s["del"].as_array().unwrap().iter().map(&g).collect();
            let mut storeys: Vec<Option<f64>> = ww::delete_walls(w, &list)?.into_iter().map(Some).collect();
            let sto = st(&s["storey"]);
            for x in s["segs"].as_array().unwrap() {
                let mut nw = ww::NewWall::new(sto.unwrap_or(0.0), v2(&x["a"]), v2(&x["b"]));
                nw.type_key = x["typeKey"].as_str().unwrap_or("ext-2x6").to_string();
                nw.guid = x["guid"].as_str().map(str::to_string);
                ww::add_wall(w, &nw, None)?;
                storeys.push(sto);
            }
            wo::settle(w, ctx, &storeys, None)?;
            Ok(J::Null)
        }
        "drawWalls" => {
            let sto = st(&s["storey"]);
            let mut ids = Vec::new();
            for x in s["segs"].as_array().unwrap() {
                let mut nw = ww::NewWall::new(sto.unwrap_or(0.0), v2(&x["a"]), v2(&x["b"]));
                nw.type_key = x["typeKey"].as_str().unwrap_or("ext-2x6").to_string();
                nw.guid = x["guid"].as_str().map(str::to_string);
                ids.push(ww::add_wall(w, &nw, None)?.0);
            }
            wo::settle(w, ctx, &[sto], None)?;
            Ok(json!({"ids": ids}))
        }
        "placeFloor" => {
            let sto = st(&s["storey"]).unwrap_or(0.0);
            let (id, _) = slabs::add_floor(
                w,
                sto,
                seed_of(&s["seed"]),
                s["mode"].as_str().unwrap_or("room"),
                s["kind"].as_str().unwrap_or("wood"),
                0.0,
                0.0,
                s["guid"].as_str(),
            )?;
            slabs::sync_derived(w, sto)?;
            Ok(json!({"id": id}))
        }
        "placeCeiling" => {
            let sto = st(&s["storey"]).unwrap_or(0.0);
            let th = s["thickness"].as_f64().unwrap_or(12.7);
            let (id, _) = slabs::add_ceiling(
                w,
                sto,
                seed_of(&s["seed"]),
                s["mode"].as_str().unwrap_or("room"),
                num(&s["height"]),
                th,
                s["guid"].as_str(),
            )?;
            slabs::sync_derived(w, sto)?;
            Ok(json!({"id": id}))
        }
        "changeDerived" => {
            let list = match s["list"].as_str().unwrap_or("") {
                "floors" => &i.floors,
                "ceilings" => &i.ceilings,
                "roofs" => &i.roofs,
                _ => &i.spaces,
            };
            let guid = list.get(s["idx"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default();
            let c = &s["changes"];
            let ch = DerivedChange {
                thickness: c["thickness"].as_f64(),
                offset: c["offset"].as_f64(),
                height: c["height"].as_f64(),
                pitch: c["pitch"].as_f64(),
                overhang: c["overhang"].as_f64(),
                gables: c["gables"].as_array().map(|a| a.iter().filter_map(J::as_f64).collect()),
                name: c["name"].as_str().map(str::to_string),
                number: c["number"].as_str().map(str::to_string),
                ..Default::default()
            };
            let (kind, storey) = slabs::update_derived(w, &guid, &ch)?;
            if let Some(sto) = storey {
                slabs::sync_derived(w, sto)?;
            }
            Ok(json!({"kind": kind, "storey": storey}))
        }
        "removeDerived" => {
            let mut guids = Vec::new();
            for r in s["refs"].as_array().unwrap() {
                let list = match r[0].as_str().unwrap_or("") {
                    "floors" => &i.floors,
                    "ceilings" => &i.ceilings,
                    "roofs" => &i.roofs,
                    _ => &i.spaces,
                };
                guids.push(list.get(r[1].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default());
            }
            let sts = slabs::delete_derived(w, &guids)?;
            let list: Vec<Option<f64>> = sts.iter().copied().map(Some).collect();
            wo::settle(w, ctx, &list, None)?;
            Ok(json!({"storeys": sts}))
        }
        "hold" => {
            let ceiling = s["list"].as_str() == Some("ceilings");
            let list = if ceiling { &i.ceilings } else { &i.floors };
            let guid = list.get(s["idx"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default();
            let d = slabs::read_derived(w)?;
            let (id, storey, seed) = if ceiling {
                let x = d.ceilings.iter().find(|y| y.guid == guid).unwrap();
                (x.id, x.storey, x.seed)
            } else {
                let x = d.floors.iter().find(|y| y.guid == guid).unwrap();
                (x.id, x.storey, x.seed)
            };
            let l = slabs::storey_loops(w, storey.unwrap())?;
            let room = cc_bim::draw::rooms::loop_at(&l.loops.rooms, seed).unwrap();
            slabs::hold_surface(w, ceiling, id, &room.poly, &room.holes)?;
            Ok(J::Null)
        }
        "syncOne" => {
            let r = slabs::sync_derived(w, st(&s["storey"]).unwrap_or(0.0))?;
            Ok(json!({"made": r.made, "changed": r.changed, "dropped": r.dropped}))
        }
        "read" => {
            let d = slabs::read_derived(w)?;
            Ok(json!({
                "spaces": d.spaces.iter().map(|x| json!({"n": x.number, "name": x.name, "seed": x.seed, "bounds": x.bounds, "fl": x.floor_link, "cl": x.ceiling_link})).collect::<Vec<_>>(),
                "floors": d.floors.iter().map(|x| json!({"mode": x.mode, "seed": x.seed, "held": x.held.is_some()})).collect::<Vec<_>>(),
                "ceilings": d.ceilings.iter().map(|x| json!({"mode": x.mode, "seed": x.seed, "held": x.held.is_some(), "h": x.height})).collect::<Vec<_>>(),
            }))
        }
        "loops" => {
            let l = slabs::storey_loops(w, st(&s["storey"]).unwrap_or(0.0))?;
            Ok(json!({
                "rooms": l.loops.rooms.iter().map(|r| json!({"poly": r4(&r.poly), "holes": r.holes.iter().map(|h| r4(h)).collect::<Vec<_>>(), "area": r.area, "perimeter": r.perimeter})).collect::<Vec<_>>(),
                "outlines": l.loops.outlines.iter().map(|o| json!({"poly": r4(&o.poly), "area": o.area})).collect::<Vec<_>>(),
                "walls": l.walls.iter().map(|x| x.guid.clone()).collect::<Vec<_>>(),
                "polys": l.wall_polys.iter().map(|(k, p)| json!([k, r4(p)])).collect::<Vec<_>>(),
            }))
        }
        other => panic!("unknown step {other}"),
    }
}

fn run_file(file: &str) -> usize {
    let bases = load("space_sync_bases_oracle.json");
    let d = load(file);
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let b = &bases["info"][sc["base"].as_str().unwrap()];
        let strs = |k: &str| -> Vec<String> { b[k].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect() };
        let info = Info {
            walls: strs("walls"),
            levels: b["levels"].as_array().unwrap().iter().map(|l| (f(&l["id"]), l["guid"].as_str().map(str::to_string))).collect(),
            floors: strs("floors"),
            ceilings: strs("ceilings"),
            roofs: strs("roofs"),
            spaces: strs("spaces"),
        };
        let steps = sc["steps"].as_array().unwrap().clone();
        run_op(b["text"].as_str().unwrap().to_string(), &sc["op"], move |w| {
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &info) {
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
fn rooms_on_models_with_rooms_agree_when_walls_change() {
    assert!(run_file("space_sync_walls_oracle.json") >= 10);
}
#[test]
fn floors_ceilings_and_spaces_agree_with_the_javascript() {
    assert!(run_file("space_sync_derived_oracle.json") >= 10);
}
#[test]
fn roofs_over_rooms_agree_with_the_javascript() {
    assert!(run_file("space_sync_roof_oracle.json") >= 7);
}
#[test]
fn separators_and_curved_walls_agree_with_the_javascript() {
    assert!(run_file("space_sync_sep_oracle.json") >= 8);
}
