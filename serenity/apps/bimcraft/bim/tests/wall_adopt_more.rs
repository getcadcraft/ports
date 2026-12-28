//! The 0.17 additions to wall-adopt.js (draw/wall_adopt.rs: `shared_placements`, `type_plan`, `join_check`, `adopt_plan`) and the
//! readers they stand on (draw/wall_model.rs: model-walls.js readWalls / readJoinRecords). Expected values come from the JavaScript
//! (BimCraft 0.17.0), recorded in data/wall_adopt_more_oracle.json by:
//!   node tests/wall_adopt_more_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashMap;

use cc_bim::draw::wall_adopt as wa;
use cc_bim::draw::wall_model as wm;
use cc_bim::draw::writer::W;
use common_e::{close, edits, f, load, open};
use serde_json::{Value as J, json};

/// The text of each file: whole, or a small edit of another.
fn texts(d: &J) -> HashMap<String, String> {
    let t = d["texts"].as_object().unwrap();
    let mut out: HashMap<String, String> = HashMap::new();
    for (k, v) in t {
        if let Some(s) = v.as_str() {
            out.insert(k.clone(), s.to_string());
        }
    }
    for (k, v) in t {
        if v.is_object() {
            let base = out.get(v["from"].as_str().unwrap()).unwrap().clone();
            out.insert(k.clone(), edits(&base, &v["edits"]));
        }
    }
    out
}

fn line_pts(v: &Option<Vec<[f64; 2]>>) -> J {
    v.as_ref().map_or(J::Null, |l| J::Array(l.iter().map(|q| pt(*q)).collect()))
}
fn pt(p: [f64; 2]) -> J {
    json!([p[0], p[1]])
}

fn wall_json(x: &wm::ModelWall) -> J {
    let mut join_off = serde_json::Map::new();
    join_off.insert("a".into(), json!(x.join_off.a));
    join_off.insert("b".into(), json!(x.join_off.b));
    if let Some(s) = x.join_off.step {
        join_off.insert("step".into(), json!(s));
    }
    let st = |e: &Option<cc_bim::draw::wall_outlines::EndStyle>| {
        e.as_ref().map(|e| json!({ "style": e.style, "through": e.through, "other": e.other }))
    };
    if x.join_off.st_a.is_some() || x.join_off.st_b.is_some() {
        let mut o = serde_json::Map::new();
        if let Some(v) = st(&x.join_off.st_a) {
            o.insert("a".into(), v);
        }
        if let Some(v) = st(&x.join_off.st_b) {
            o.insert("b".into(), v);
        }
        join_off.insert("st".into(), J::Object(o));
    }
    let b = &x.base;
    json!({
        "guid": b.guid, "storey": b.storey, "a": pt(b.a), "b": pt(b.b), "len": b.len, "t": b.t, "z": b.z, "bulge": x.bulge,
        "justification": x.justification, "joinOff": join_off, "ts": x.ts, "te": x.te, "fix": x.fix, "height": b.height, "typeKey": b.type_key,
        "extSide": b.ext_side, "mark": x.mark, "referenceIssue": x.reference_issue, "hasAssembly": x.assembly_layers.is_some(),
        "opt": x.opt.as_ref().map(|(s, o)| json!([s, o])),
        "stackMark": x.stack_mark.as_ref().map(|s| json!({ "id": s.id, "type": s.ty, "k": s.k, "n": s.n })),
        "hostTie": x.host_tie.as_ref().map(|h| json!({ "host": h.host, "side": h.side, "gap": h.gap, "start": h.start, "end": h.end, "dir": h.dir })),
        "joins": x.joins.as_ref().map(|l| l.iter().map(|j| {
            let mut o = json!({ "other": j.other, "pos": j.pos, "otherPos": j.other_pos, "kind": j.kind, "key": j.key });
            if let (Some(s), Some(t), Some(m)) = (j.style, j.through, o.as_object_mut()) {
                m.insert("style".into(), json!(s));
                m.insert("through".into(), json!(t));
            }
            o
        }).collect::<Vec<_>>()),
        "half": x.half.as_ref().map(|h| json!({ "run": h.run, "bounds": h.bounds, "cap": h.cap, "capThickness": h.cap_thickness, "capOverhang": h.cap_overhang })),
        "shape": x.shape.as_ref().map(|s| json!({ "profile": s[0], "attachTop": s[1], "attachBase": s[2], "slant": s[3] })),
        "keynote": x.keynote, "taperIssue": x.taper_issue, "showOn": x.show_on, "showAs": x.show_as,
    })
}

fn plan_json(p: &wa::Plan) -> J {
    json!({
        "convert": p.convert.iter().map(|c| {
            let i = &c.info;
            json!({
                "guid": i.guid, "id": i.id, "name": i.name, "storey": i.storey, "a": pt(i.a), "b": pt(i.b), "len": i.len, "t": i.t, "height": i.height,
                "base": i.base, "foot": i.foot.iter().map(|p| pt(*p)).collect::<Vec<_>>(), "extSide": i.ext_side, "justification": i.justification,
                "exterior": i.exterior, "typeId": i.type_id, "set": i.set, "lp": i.lp, "itemId": i.item_id, "items": i.items,
                "layers": i.layers.iter().map(|l| json!({ "mat": l.mat, "t": l.t })).collect::<Vec<_>>(),
                "profile": i.profile.as_ref().map(|p| {
                    let mut o = serde_json::Map::new();
                    if p.top.is_some() {
                        o.insert("top".into(), line_pts(&p.top));
                    }
                    if p.bottom.is_some() {
                        o.insert("bottom".into(), line_pts(&p.bottom));
                    }
                    J::Object(o)
                }),
                "off": { "a": c.off.0, "b": c.off.1 },
                "type": { "key": c.ty.key, "have": c.ty.have, "typeId": c.ty.type_id, "recipe": c.ty.recipe },
            })
        }).collect::<Vec<_>>(),
        "refused": p.refused.iter().map(|r| json!({ "guid": r.guid, "name": r.name, "reason": r.reason })).collect::<Vec<_>>(),
        "already": p.already,
    })
}

#[test]
fn walls_records_sharing_and_plans() {
    let d = load("wall_adopt_more_oracle.json");
    let t = texts(&d);
    let mut n_plans = 0;
    for c in d["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut api = open(t.get(name).unwrap().clone());
        let mut w = W::new(&mut api).unwrap();
        let rows = wm::read_model_walls(&mut w, None).map(|v| v.iter().map(wall_json).collect::<Vec<_>>()).unwrap();
        close(&J::Array(rows), &c["walls"]["ok"], &format!("{name}: walls"));
        let recs: Vec<J> = wm::read_join_records(&mut w)
            .unwrap()
            .iter()
            .map(|r| json!({ "key": r.join.key, "kind": r.join.kind, "a": { "guid": r.join.a.guid, "pos": r.join.a.pos }, "b": { "guid": r.join.b.guid, "pos": r.join.b.pos }, "style": r.style, "through": r.through }))
            .collect();
        close(&J::Array(recs), &c["records"]["ok"], &format!("{name}: join records"));
        let s = wa::sharing(&w).unwrap();
        let sorted = |m: &HashMap<u64, usize>| -> J {
            let mut v: Vec<(u64, usize)> = m.iter().map(|(k, v)| (*k, *v)).collect();
            v.sort_by(|a, b| f64::from_bits(a.0).total_cmp(&f64::from_bits(b.0)));
            J::Array(v.into_iter().map(|(k, v)| json!([f64::from_bits(k), v])).collect())
        };
        let mut pl: Vec<f64> = s.placements.iter().map(|k| f64::from_bits(*k)).collect();
        pl.sort_by(f64::total_cmp);
        close(
            &json!({ "shapes": sorted(&s.shapes), "reps": sorted(&s.reps), "placements": pl }),
            &c["sharing"]["ok"],
            &format!("{name}: sharing"),
        );
        for p in c["plans"].as_array().unwrap() {
            let guids: Vec<String> = p["guids"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
            let got = wa::adopt_plan(&mut w, &guids);
            match (&got, p["out"]["threw"].as_str()) {
                (Ok(plan), None) => close(&plan_json(plan), &p["out"]["ok"], &format!("{name}: plan {guids:?}")),
                (Err(e), Some(m)) => assert_eq!(e.0, m),
                (Ok(_), Some(m)) => panic!("{name}: the JavaScript threw {m}"),
                (Err(e), None) => panic!("{name}: Rust threw {}", e.0),
            }
            n_plans += 1;
        }
    }
    assert!(n_plans > 200, "{n_plans} plans");
    let _ = f;
}

#[test]
fn sync_joins_matches_the_javascript() {
    let d = load("wall_adopt_more_oracle.json");
    let t = texts(&d);
    let ops = d["syncOps"].as_array().unwrap();
    assert!(ops.len() > 10);
    for op in ops {
        let text = t.get(op["text"].as_str().unwrap()).unwrap().clone();
        common_e::run_op(text, op, |w: &mut W<'_>| {
            let rows = wm::read_model_walls(w, None)?;
            let (added, removed) = wm::sync_joins(w, &rows)?;
            Ok(json!({ "added": added, "removed": removed }))
        });
    }
}

#[test]
fn write_type_and_thicker_match_the_javascript() {
    let d = load("wall_adopt_more_oracle.json");
    let t = texts(&d);
    for op in d["typeOps"].as_array().unwrap() {
        let text = t.get(op["text"].as_str().unwrap()).unwrap().clone();
        let guids: Vec<String> = op["guids"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        common_e::run_op(text, op, |w: &mut W<'_>| {
            let plan = wa::adopt_plan(w, &guids)?;
            let mut keys = Vec::new();
            for c in &plan.convert {
                keys.push(wa::write_type(w, c)?);
            }
            Ok(json!({ "keys": keys, "n": plan.convert.len() }))
        });
    }
    let thick = d["thickOps"].as_array().unwrap();
    assert!(thick.len() > 200);
    for op in thick {
        let text = t.get(op["text"].as_str().unwrap()).unwrap().clone();
        let guid = op["guid"].as_str().unwrap().to_string();
        let mm = match &op["mm"] {
            J::String(_) => f64::NAN,
            x => f(x),
        };
        common_e::read_op(text, op, |w: &mut W<'_>| wa::thicker(w, &guid, mm));
    }
}
