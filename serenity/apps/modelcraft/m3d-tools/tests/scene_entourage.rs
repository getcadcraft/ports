//! JS-oracle tests for `cc_m3d_tools::scene_entourage` (scene-entourage.js at modelcraft-v0.16.0, Node, on a real
//! `Model` with five placed boxes, a flat platform and two loose faces): placesOf (limit 50, 2, 0), regionFor on 17
//! "where" forms (every refusal), plantTrees on 13 requests (kinds, seasons, seeds, region kinds, refusals, a bad
//! season), plantPeople on 9 (umbrellas, a line to walk along, empty and unknown mixes), setTreeSeason through five
//! seasons, clearScene. Every step runs on the one model, so the comparison after each is the whole top level
//! (placement id, matrix, component starter mark, tag, name), the tag list, the number of definitions and the counts.
//! Oracle: `node sceneent.mjs > data/scene_entourage_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::ops::{add_polygon, rect_pts};
use cc_m3d::vec::{M4, mmul, translation};
use cc_m3d_tools::scene_entourage::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/scene_entourage_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn sc(x: f64, y: f64, z: f64) -> M4 {
    [x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn setup() -> Model {
    let mut m = Model::new();
    m.change("setup", |m| {
        for (pos, s) in [
            ([0.0, 0.0, 0.0], sc(60.0, 60.0, 60.0)),
            ([20.0, 0.0, 0.0], sc(80.0, 80.0, 2.0)),
            ([-15.0, 5.0, 0.0], sc(20.0, 20.0, 20.0)),
            ([40.0, 0.0, 0.0], sc(2.0, 2.0, 2.0)),
            ([0.0, 30.0, 4.0], sc(300.0, 300.0, 2.0)),
        ] {
            let d = build_shape(m, "box", "S")?;
            let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
            cc_m3d::model::place(root, &d, &mmul(&translation(pos), &s));
        }
        let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        add_polygon(root, &rect_pts([-30.0, -30.0, 1.5], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 10.0, 6.0), None)?;
        add_polygon(root, &rect_pts([60.0, 60.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0), None)?;
        Ok(())
    })
    .expect("setup");
    m
}
fn state(m: &Model) -> Value {
    let insts: Vec<Value> = m
        .root()
        .map(|r| {
            r.insts
                .iter()
                .map(|(id, i)| json!([id, i.m.to_vec(), m.defs.get(&i.def).and_then(|d| d.starter.clone()), i.tag, i.name]))
                .collect()
        })
        .unwrap_or_default();
    let c = scene_counts(m);
    json!({"insts": insts, "tags": m.tags.iter().map(|g| g.name.clone()).collect::<Vec<_>>(), "ndefs": m.defs.len(), "counts": {"trees": c.trees, "people": c.people, "umbrellas": c.umbrellas}})
}
fn err_json(e: &SceneError) -> Value {
    match e {
        SceneError::Tool(t) => json!({"error": t.message, "code": t.code, "next": t.next}),
        SceneError::Kernel(k) => json!({"error": format!("{k:?}"), "code": "kernel"}),
    }
}
fn where_of(w: &Value) -> Where {
    let rect = w["rect"].as_array().map(|a| [0, 1, 2, 3].map(|i| a[i].as_f64().unwrap_or(f64::NAN)));
    let line = w["line"].as_array().map(|a| [0, 1].map(|i| [a[i][0].as_f64().unwrap_or(f64::NAN), a[i][1].as_f64().unwrap_or(f64::NAN)]));
    Where { instance: w["instance"].as_f64(), face: w["face"].as_f64(), rect, line, z: w["z"].as_f64() }
}
fn seed_of_json(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) if s == "NaN" => Some(f64::NAN),
        x => x.as_f64(),
    }
}

#[test]
fn scene_steps() {
    let o = oracle(ORACLE);
    let mut m = setup();
    for st in list(&o["steps"]) {
        let (label, args) = (st[0].as_str().unwrap_or(""), &st[1]);
        let got: Value = match label {
            "places" => {
                let limit = args["limit"].as_f64().unwrap_or(50.0);
                let (places, total) = places_of(&m, limit);
                json!({"total": total, "places": places})
            }
            "region" => match region_for(&m, &where_of(args)) {
                Ok(g) => {
                    let inside = g.poly.as_ref().map(|_| {
                        g.with_region(|r| match r {
                            cc_m3d_tools::scene_say::Region::Rect(_, Some(f)) => json!([f(-26.0, -27.0), f(0.0, 0.0)]),
                            _ => Value::Null,
                        })
                    });
                    let mut region = serde_json::Map::new();
                    if g.line.is_some() {
                        region.insert("line".into(), json!(g.line.map(|l| l.iter().map(|p| p.to_vec()).collect::<Vec<_>>())));
                    } else {
                        region.insert("rect".into(), json!(g.rect.to_vec()));
                    }
                    region.insert("inside".into(), inside.unwrap_or(Value::Null));
                    let mut v = json!({"region": region, "z": g.z, "avoid": g.avoid.iter().map(|b| b.to_vec()).collect::<Vec<_>>(), "label": g.label});
                    if g.poly.is_none() && g.line.is_none() && g.label != "the rectangle" {
                        v["tall"] = json!(g.tall);
                    }
                    v
                }
                Err(e) => err_json(&e),
            },
            "trees" => {
                let mut t = TreeOpts { where_: where_of(&args["where"]), ..TreeOpts::default() };
                if let Some(k) = args["kind"].as_str() {
                    t.kind = k.to_string();
                }
                if let Some(c) = args["count"].as_f64() {
                    t.count = c;
                }
                if let Some(s) = args["season"].as_str() {
                    t.season = s.to_string();
                }
                t.seed = seed_of_json(&args["seed"]);
                t.min_dist = args["minDist"].as_f64();
                t.jitter = args["jitter"].as_f64();
                let mut res = Err(SceneError::Kernel(cc_m3d::Error::Type));
                let ch = m.change("trees", |m| {
                    res = plant_trees(m, &t);
                    Ok(())
                });
                assert!(ch.is_ok());
                match res {
                    Ok(p) => {
                        let mut v =
                            json!({"placed": p.placed, "short": p.short, "kind": t.kind, "season": t.season, "z": p.z, "where": p.label});
                        if p.warning {
                            v["warning"] = json!("That placement is taller than a person; the trees stand on its top.");
                        }
                        v
                    }
                    Err(e) => err_json(&e),
                }
            }
            "people" => {
                let mut p = PeopleOpts { where_: where_of(&args["where"]), ..PeopleOpts::default() };
                if let Some(c) = args["count"].as_f64() {
                    p.count = c;
                }
                if let Some(a) = args["mix"].as_array() {
                    p.mix = a.iter().filter_map(|x| x.as_str().map(String::from)).collect();
                }
                p.umbrellas = args["umbrellas"].as_bool().unwrap_or(false);
                p.seed = seed_of_json(&args["seed"]);
                let mut res = Err(SceneError::Kernel(cc_m3d::Error::Type));
                let ch = m.change("people", |m| {
                    res = plant_people(m, &p);
                    Ok(())
                });
                assert!(ch.is_ok());
                match res {
                    Ok(r) => json!({"placed": r.placed, "umbrellas": r.umbrellas, "short": r.short, "z": r.z, "where": r.label}),
                    Err(e) => err_json(&e),
                }
            }
            "season" => {
                let mut res = Err(SceneError::Kernel(cc_m3d::Error::Type));
                let s = args["s"].as_str().unwrap_or("");
                let _ = m.change("season", |m| {
                    res = set_tree_season(m, s);
                    Ok(())
                });
                match res {
                    Ok((c, t)) => json!({"changed": c, "trees": t}),
                    Err(e) => err_json(&e),
                }
            }
            _ => {
                let w = args["w"].as_str().unwrap_or("all");
                let mut n = 0.0;
                m.change("clear", |m| {
                    n = clear_scene(m, if w == "all again" { "" } else { w });
                    Ok(())
                })
                .expect("clear");
                json!({"removed": n})
            }
        };
        let want = &st[2];
        // the JS error's own text is compared; its class (RangeError for a plain Error) is not modelled
        let mut want = want.clone();
        if let Some(obj) = want.as_object_mut() {
            obj.remove("type");
        }
        // the JS result of regionFor carries `tall: false` only where it built it (an instance); trees add `where`
        let mut got = got;
        if label == "region" {
            if let (Some(g), Some(w)) = (got.as_object_mut(), want.as_object_mut()) {
                if !w.contains_key("tall") {
                    g.remove("tall");
                }
            }
        }
        same(&got, &want, &format!("{label} {args}"));
        same(&state(&m), &st[3], &format!("state after {label} {args}"));
    }
}
