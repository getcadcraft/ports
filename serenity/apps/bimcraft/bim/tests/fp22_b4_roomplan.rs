//! room-plan.js (BimCraft 0.17.0) against the JavaScript (oracle file data/fp22_b4_roomplan_oracle.json):
//!   node tests/oracle_js/fp22_b4_roomplan.mjs tests/data <bimcraft-0.17.0 release folder>
//! The search is compared step by step (fit, cuts, shared walls, door tree, scores, climbs, the searches themselves) and through whole plans.
mod fp22_b2_common;
use cc_bim::jsv::{jnum, jstr};
use cc_bim::room_plan as rp;
use rp::{Ctx, Room, Tree};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_roomplan_oracle.json");

fn n(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn room(v: &J) -> Room {
    Room { name: v["name"].as_str().unwrap_or("").to_string(), area: n(&v["area"]), width: n(&v["width"]), depth: n(&v["depth"]) }
}
fn rooms(v: &J) -> Vec<Room> {
    v.as_array().map(|a| a.iter().map(room).collect()).unwrap_or_default()
}
fn room_json(r: &Room) -> J {
    json!({ "name": r.name, "area": jnum(r.area), "width": jnum(r.width), "depth": jnum(r.depth) })
}
fn refused(e: rp::Refuse) -> J {
    json!({ "refused": e.key, "fill": e.fill })
}
fn ok(j: J) -> J {
    j
}
/// What the oracle's wrapper records: `{ ok }` or `{ refused, fill }`; a key that is a JavaScript error message is a throw.
fn wrap(r: Result<J, rp::Refuse>) -> Result<J, String> {
    match r {
        Ok(j) => Ok(json!({ "ok": j })),
        Err(e) if e.key.starts_with('(') => Err(e.key),
        Err(e) => Ok(refused(e)),
    }
}
fn arr4(c: [f64; 4]) -> J {
    json!([jnum(c[0]), jnum(c[1]), jnum(c[2]), jnum(c[3])])
}
fn cell(v: &J) -> [f64; 4] {
    [n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3])]
}
fn ctx_of(rooms: Vec<Room>, o: &J) -> Ctx {
    let g = |k: &str, d: f64| o.get(k).and_then(J::as_f64).unwrap_or(d);
    Ctx {
        rooms,
        to: g("to", 0.184),
        ti: g("ti", 0.114),
        door: g("door", 0.914),
        entrance: g("entrance", 0.0) as usize,
        outline: o.get("outline").filter(|x| !x.is_null()).map(|x| (n(&x["width"]), n(&x["depth"]))),
        evals: 0,
    }
}
fn fit_json(f: &rp::Fitted) -> J {
    json!({ "W": jnum(f.w), "D": jnum(f.d), "dom": arr4(f.dom), "cells": f.cells.iter().map(|c| arr4(*c)).collect::<Vec<_>>(), "clear": f.clear.iter().map(|c| arr4(*c)).collect::<Vec<_>>(), "demand": f.demand.iter().map(|x| jnum(*x)).collect::<Vec<_>>() })
}
fn edge_json(e: &rp::Edge) -> J {
    json!({ "to": e.to, "axis": e.axis.to_string(), "at": jnum(e.at), "lo": jnum(e.lo), "hi": jnum(e.hi) })
}

fn fit_case(doc: &J, i: usize) -> Option<(Ctx, Tree, f64)> {
    let c = doc["fitCases"].get(i)?;
    Some((ctx_of(rooms(&c["rooms"]), &c["o"]), Tree::from_json(&c["tree"])?, n(&c["asp"])))
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let a2 = a.get(2).cloned().unwrap_or(J::Null);
    let a3 = a.get(3).cloned().unwrap_or(J::Null);
    Some(Ok(match f {
        "expandRooms" => {
            let k = a0.as_str()?;
            let list = doc["lists"].get(k);
            return Some(wrap(rp::expand_rooms(list).map(|r| J::Array(r.iter().map(room_json).collect()))));
        }
        "entranceIndex" => {
            let rs = rooms(&doc["rs"][a0.as_str()?]);
            let named = doc["names"].get(a1.as_u64()? as usize).filter(|v| !v.is_null() || a1.as_u64() == Some(1));
            // names[0] is undefined (null in the file), names[1] is null: both read as "not given"
            return Some(wrap(rp::entrance_index(&rs, named).map(|i| json!(i))));
        }
        "mergeRuns" => {
            let cuts: Vec<rp::Cut> = doc["cutsets"][a0.as_str()?]
                .as_array()?
                .iter()
                .map(|c| rp::Cut { v: c["v"] == true, at: n(&c["at"]), s0: n(&c["s0"]), s1: n(&c["s1"]) })
                .collect();
            ok(J::Array(
                rp::merge_runs(&cuts).iter().map(|c| json!({ "v": c.v, "at": jnum(c.at), "s0": jnum(c.s0), "s1": jnum(c.s1) })).collect(),
            ))
        }
        "copyTree" => {
            let t = Tree::from_json(&doc["trees"][a0.as_str()?])?;
            ok(json!({ "tree": t.copy().to_json(), "same": matches!(t.root, rp::Child::Leaf(_)) }))
        }
        "innerNodes" => {
            let t = Tree::from_json(&doc["trees"][a0.as_str()?])?;
            ok(J::Array(t.inner_nodes().iter().map(|&i| t.node_json(i)).collect()))
        }
        "leafSlots" => {
            let t = Tree::from_json(&doc["trees"][a0.as_str()?])?;
            ok(J::Array(t.leaf_slots().iter().map(|&(i, k)| json!([t.node_json(i), if k == 0 { "a" } else { "b" }])).collect()))
        }
        "fit" => {
            let (ctx, tree, asp) = fit_case(doc, a0.as_u64()? as usize)?;
            ok(fit_json(&rp::fit(&tree, &ctx, asp)))
        }
        "cutLines" => {
            let (ctx, tree, asp) = fit_case(doc, a0.as_u64()? as usize)?;
            let f = rp::fit(&tree, &ctx, asp);
            let (cells, cuts) = rp::cut_all(&tree, &f);
            ok(
                json!({ "cells": cells.iter().map(|c| arr4(*c)).collect::<Vec<_>>(), "cuts": cuts.iter().map(|c| json!({ "v": c.v, "at": jnum(c.at), "s0": jnum(c.s0), "s1": jnum(c.s1) })).collect::<Vec<_>>() }),
            )
        }
        "sharedWalls" => {
            let (ctx, tree, asp) = fit_case(doc, a0.as_u64()? as usize)?;
            let f = rp::fit(&tree, &ctx, asp);
            ok(J::Array(rp::shared_walls(&f, n(&a1)).iter().map(|v| J::Array(v.iter().map(edge_json).collect())).collect()))
        }
        "outerSide" => {
            let (ctx, tree, asp) = fit_case(doc, a0.as_u64()? as usize)?;
            let f = rp::fit(&tree, &ctx, asp);
            ok(J::Array(
                (0..ctx.rooms.len())
                    .map(|r| {
                        rp::outer_side(&f, r, n(&a1)).map_or(
                            J::Null,
                            |s| json!({ "axis": s.axis.to_string(), "at": jnum(s.at), "lo": jnum(s.lo), "hi": jnum(s.hi) }),
                        )
                    })
                    .collect(),
            ))
        }
        "doorTree" => {
            let (ctx, tree, asp) = fit_case(doc, a0.as_u64()? as usize)?;
            let f = rp::fit(&tree, &ctx, asp);
            let r = rp::door_tree(&rp::shared_walls(&f, ctx.door), &ctx.rooms, ctx.entrance);
            ok(json!({
                "cost": r.cost.iter().map(|c| if c.is_infinite() { jstr("Infinity") } else { jnum(*c) }).collect::<Vec<_>>(),
                "via": r.via.iter().map(|v| v.map_or(J::Null, |(from, e)| json!({ "from": from, "edge": edge_json(&e) }))).collect::<Vec<_>>(),
            }))
        }
        "score" => {
            let (mut ctx, tree, asp) = fit_case(doc, a0.as_u64()? as usize)?;
            let s = rp::score_tree(&tree, &mut ctx, asp);
            ok(json!({ "s": jnum(s), "evals": ctx.evals }))
        }
        "climb" => {
            let (mut ctx, mut tree, asp) = fit_case(doc, a0.as_u64()? as usize)?;
            let s = rp::climb(&mut tree, &mut ctx, asp, a1.as_u64()? as usize);
            ok(json!({ "s": jnum(s), "evals": ctx.evals, "tree": tree.to_json() }))
        }
        "shapeOff" => {
            let r = room(&doc["shapeRooms"][a0.as_u64()? as usize]);
            let c: Vec<f64> = a1.as_array()?.iter().map(|x| if x == "NaN" { f64::NAN } else { n(x) }).collect();
            let (ratio, off) = rp::shape_off(&r, [c[0], c[1], c[2], c[3]]);
            ok(json!({ "ratio": jnum(ratio), "off": jnum(off) }))
        }
        "halve" | "strip" => {
            let order: Vec<usize> = match a0.as_str()? {
                "id3" => vec![0, 1, 2],
                "id4" => vec![0, 1, 2, 3],
                "big5" => vec![1, 0, 2, 4, 3],
                "one" => vec![2],
                _ => vec![3, 1],
            };
            let rs: Vec<Room> = if a1 == "r5" {
                vec![
                    room(&json!({"name":"Hall","area":7,"width":0,"depth":0})),
                    room(&json!({"name":"Living","area":22,"width":0,"depth":0})),
                    room(&json!({"name":"Kitchen","area":11,"width":0,"depth":0})),
                    room(&json!({"name":"Bed 1","area":13,"width":0,"depth":0})),
                    room(&json!({"name":"Bath","area":5,"width":0,"depth":0})),
                ]
            } else {
                vec![
                    room(&json!({"name":"Hall","area":6,"width":0,"depth":0})),
                    room(&json!({"name":"Living","area":24,"width":6,"depth":4})),
                    room(&json!({"name":"Kitchen","area":12,"width":0,"depth":0})),
                    room(&json!({"name":"Bath","area":6,"width":2,"depth":3})),
                ]
            };
            let t = if f == "halve" { rp::halve(&order, &rs, n(&a2), n(&a3)) } else { rp::strip(&order, &rs, n(&a2), n(&a3)) };
            ok(t.to_json())
        }
        "search" => {
            let c = doc["searchCases"].get(a0.as_u64()? as usize)?;
            let mut ctx = ctx_of(rooms(&c[1]), &c[2]);
            let r = rp::search(&mut ctx);
            let single = ctx.rooms.len() == 1;
            ok(
                json!({ "tree": r.tree.to_json(), "aspect": jnum(r.aspect), "s": if single { J::Null } else { jnum(r.s) }, "evals": ctx.evals }),
            )
        }
        "planRooms" => {
            if a0 == "noArg" {
                return Some(wrap(rp::plan_rooms(&json!({}))));
            }
            return Some(wrap(rp::plan_rooms(&doc["plans"][a0.as_str()?])));
        }
        "errorFill" => {
            let fills = [
                J::Null,
                J::Null,
                json!({}),
                json!({ "need": 10, "have": 8, "rooms": 7 }),
                json!({ "need": 0, "have": 1 }),
                json!({ "name": "x" }),
                json!({ "need": "a", "have": null, "rooms": 3, "extra": 5 }),
                json!(5),
                json!("str"),
            ];
            let a = |v: Option<&J>| match v {
                None => jstr("Aundefined"),
                Some(J::Null) => jstr("Anull"),
                Some(J::String(s)) => jstr(&format!("A{s}")),
                Some(other) => jstr(&format!("A{other}")),
            };
            let f = fills.get(a0.as_u64()? as usize)?;
            ok(rp::error_fill(f, &a))
        }
        "parseRoomLines" => {
            let (rs, sk) = if a0 == "big" {
                let t: String = (0..150).map(|i| format!("Room {i}; {}", i + 1)).collect::<Vec<_>>().join("\n");
                let (r, s) = rp::parse_room_lines(&t);
                return Some(Ok(json!({ "n": r.len(), "first": r.first(), "last": r.last(), "skipped": s })));
            } else {
                match &doc["texts"][a0.as_str()?] {
                    J::String(s) => rp::parse_room_lines(s),
                    J::Null if a0 == "nulls" => rp::parse_room_lines(""),
                    J::Number(x) => rp::parse_room_lines(&x.to_string()),
                    _ => return None,
                }
            };
            ok(json!({ "rooms": rs, "skipped": sk }))
        }
        _ => return None,
    }))
}

#[test]
fn room_plan_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 750, &run);
    assert!(
        bad.is_empty(),
        "{} differ, first: {:#?}",
        bad.len(),
        bad.iter().take(5).map(|s| s.chars().take(1500).collect::<String>()).collect::<Vec<_>>()
    );
}
