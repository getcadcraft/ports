//! plan2d_walls.rs (plan2d/walls.js and walls/joinstyle.js, CadCraft 0.17.0) against the JavaScript.
//! `tests/data/plan2d_walls_oracle.json` was made by `node plan2d_walls_oracle.mjs <0.17.0 app dir> > data/plan2d_walls_oracle.json`;
//! inputs and expected results both come from it.
use cc_cad_geom::plan2d_walls::*;
use serde_json::{Value, json};
use std::collections::HashSet;

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn pt(v: &Value) -> P {
    P { x: v["x"].as_f64().unwrap(), y: v["y"].as_f64().unwrap() }
}
fn pj(p: P) -> Value {
    json!({"x": p.x, "y": p.y})
}
fn join_json(j: &Join) -> Value {
    let mut o = json!({"o": j.o, "me": j.me, "ot": j.ot, "k": j.k.to_string()});
    if let Some(st) = &j.st {
        o["st"] = json!(st);
        o["th"] = json!(j.th);
    }
    o
}
fn model_json(m: &Option<WallModel>) -> Value {
    let Some(m) = m else { return Value::Null };
    json!({"id": m.id, "a": pj(m.a), "b": pj(m.b), "t": m.t, "f": m.f, "flip": m.flip, "scale": m.scale, "g": m.g,
        "jn": m.jn.iter().map(join_json).collect::<Vec<_>>(), "jo": m.jo, "lj": m.lj, "h": m.h, "ops": m.ops.iter().map(Op::to_value).collect::<Vec<_>>()})
}
fn geom_json(g: &Geom) -> Value {
    let line = |l: &Line| {
        let mut o = json!({"x1": l.x1, "y1": l.y1, "x2": l.x2, "y2": l.y2});
        if l.dash {
            o["dash"] = json!(1);
        }
        o
    };
    json!({"lines": g.lines.iter().map(line).collect::<Vec<_>>(),
        "arcs": g.arcs.iter().map(|a| { let mut o = json!({"cx": a.cx, "cy": a.cy, "r": a.r, "a0": a.a0, "a1": a.a1}); if a.dash { o["dash"] = json!(1); } o }).collect::<Vec<_>>(),
        "fills": g.fills})
}
fn data_json(d: &Option<WallData>) -> Value {
    d.as_ref().map_or(Value::Null, WallData::to_value)
}
fn cut_json(c: &Cut) -> Value {
    json!({"left": c.left, "right": c.right})
}
fn cw(v: &Value) -> CornerWall {
    let a = |k: &str| [v[k][0].as_f64().unwrap(), v[k][1].as_f64().unwrap()];
    CornerWall { p: a("p"), d: a("d"), h: v["h"].as_f64().unwrap() }
}
fn set(v: &Value) -> Option<HashSet<usize>> {
    v.as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap() as usize).collect())
}
fn line_of(v: &Value) -> WallLine {
    WallLine { id: v["id"].clone(), a: pt(&v["a"]), b: pt(&v["b"]), t: v["t"].as_f64().unwrap() }
}

#[test]
fn walls_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/plan2d_walls_oracle.json")).unwrap();
    for (name, sc) in all["scenes"].as_object().unwrap() {
        let ents = sc["ents"].as_array().unwrap();
        let models: Vec<Option<WallModel>> = ents.iter().map(model).collect();
        let want: Vec<Value> = models.iter().map(model_json).collect();
        same(&Value::Array(want), &sc["models"], &format!("{name} models"));
        let live: Vec<&WallModel> = models.iter().flatten().collect();
        let mut ci = 0;
        for (i, m) in models.iter().enumerate() {
            let Some(m) = m else { continue };
            same(&geom_json(&geometry(m, &live)), &sc["geom"][i], &format!("{name} geometry {i}"));
            same(&canonical(&ents[i], m), &sc["canon"][ci], &format!("{name} canonical {i}"));
            ci += 1;
        }
    }
    for c in all["clean"].as_array().unwrap() {
        same(&data_json(&clean_wall(&c["raw"])), &c["out"], &format!("clean {}", c["raw"]));
    }
    for c in all["text"].as_array().unwrap() {
        if c.get("data").is_some() && c.get("back").is_some() && c["out"].get("xd").is_some() {
            let w = with_wall_data(&c["e"], &c["data"]);
            same(&w, &c["out"], "withWallData");
            same(&data_json(&wall_data(&w)), &c["back"], "wallData back");
        } else if c.get("isWall").is_some() {
            assert_eq!(is_wall(&c["e"]), c["isWall"].as_bool().unwrap());
            same(&data_json(&wall_data(&c["e"])), &c["back"], "wallData rows");
        } else {
            same(&data_json(&wall_data(&c["e"])), &Value::Null, "wallData bad json");
        }
    }
    for c in all["follow"].as_array().unwrap() {
        let changes: Vec<Change> = c["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| Change { id: x["id"].clone(), a0: pt(&x["a0"]), b0: pt(&x["b0"]), a1: pt(&x["a1"]), b1: pt(&x["b1"]) })
            .collect();
        let walls: Vec<WallLine> = c["walls"].as_array().unwrap().iter().map(line_of).collect();
        let pairs: Option<Vec<(Value, Value)>> = c["joined"].as_array().map(|l| l.iter().map(|p| (p[0].clone(), p[1].clone())).collect());
        let f = |a: &Value, b: &Value| pairs.as_ref().is_some_and(|l| l.iter().any(|(x, y)| (x == a && y == b) || (x == b && y == a)));
        let got = follow_moves(&changes, &walls, if pairs.is_some() { Some(&f) } else { None });
        let g: Vec<Value> = got.iter().map(|(id, a, b)| json!([id, pj(*a), pj(*b)])).collect();
        same(&Value::Array(g), &c["out"], "followMoves");
    }
    for c in all["snap"].as_array().unwrap() {
        let walls: Vec<WallLine> = c["walls"].as_array().unwrap().iter().map(line_of).collect();
        let skip = if c["skip"].is_null() { None } else { Some(c["skip"].clone()) };
        same(&pj(snap_end(pt(&c["p"]), &walls, c["reach"].as_f64().unwrap(), skip.as_ref())), &c["out"], "snapEnd");
    }
    for c in all["offset"].as_array().unwrap() {
        let pts: Vec<P> = c["pts"].as_array().unwrap().iter().map(pt).collect();
        let g: Vec<Value> = offset_chain(&pts, c["d"].as_f64().unwrap(), c["closed"].as_bool().unwrap()).into_iter().map(pj).collect();
        same(&Value::Array(g), &c["out"], "offsetChain");
    }
    // place / fits on the "openings" wall
    let sc = &all["scenes"]["openings"];
    let m = model(&sc["ents"][0]).unwrap();
    for c in all["place"].as_array().unwrap() {
        if c.get("fit").is_some() {
            let op = clean_op(&c["op"]).unwrap();
            let skip = c["skip"].as_i64().and_then(|s| usize::try_from(s).ok());
            let got = match fits(&m, &op, skip) {
                Fit::Yes => "yes",
                Fit::Long => "long",
                Fit::Overlap => "overlap",
                Fit::Pocket => "pocket",
            };
            assert_eq!(got, c["fit"].as_str().unwrap(), "fits {} skip {}", c["op"], c["skip"]);
        } else {
            let p = place_at(&m, pt(&c["p"]));
            same(&json!({"at": p.at, "side": p.side, "d": p.d, "inside": p.inside}), &c["out"], "placeAt");
        }
    }
    for g in all["grips"].as_array().unwrap() {
        let e = &g["e"];
        let only = set(&g["only"]);
        let got: Vec<Value> = wall_grips(e, only.as_ref())
            .iter()
            .map(|k| {
                let mut o = json!({"x": k.x, "y": k.y, "key": k.key});
                if let Some(s) = k.shape {
                    o["shape"] = json!(s);
                    o["ux"] = json!(k.ux);
                    o["uy"] = json!(k.uy);
                    o["kind"] = json!("wall");
                    o["name"] = json!(k.name);
                }
                o
            })
            .collect();
        same(&Value::Array(got), &g["grips"], "wallGrips");
        for mv in g["moves"].as_array().unwrap() {
            same(&wall_grip_move(e, mv["key"].as_str().unwrap(), pt(&mv["to"])), &mv["out"], &format!("wallGripMove {}", mv["key"]));
        }
        for a in g["acts"].as_array().unwrap() {
            same(&wall_grip_act(e, a["key"].as_str().unwrap()).unwrap_or(Value::Null), &a["out"], &format!("wallGripAct {}", a["key"]));
        }
    }
    let m0 = model(&sc["ents"][0]);
    for h in all["hold"].as_array().unwrap() {
        let m1 = if h["e1"].is_null() { None } else { model(&h["e1"]) };
        let (Some(a), keep) = (m0.as_ref(), set(&h["keep"])) else { panic!() };
        let got = match &m1 {
            Some(b) => hold_openings(a, b, keep.as_ref()),
            None => None,
        };
        let got_j = got.map_or(Value::Null, |o| Value::Array(o.iter().map(Op::to_value).collect()));
        same(&got_j, &h["out"], "holdOpenings");
    }
    for c in all["corner"].as_array().unwrap() {
        let r = corner_ends(
            &cw(&c["A"]),
            &cw(&c["B"]),
            c["style"].as_str().unwrap(),
            c["through"].as_str().unwrap(),
            c["tol"].as_f64().unwrap(),
        );
        same(
            &json!({"a": cut_json(&r.a), "b": cut_json(&r.b), "style": r.style}),
            &c["out"],
            &format!("cornerEnds {} {} {}", c["style"], c["through"], c["B"]),
        );
    }
    for c in all["tokens"].as_array().unwrap() {
        if let Some(t) = c.get("t") {
            let (s, th) = parse_style_token(t.as_str().unwrap_or(""));
            same(&json!({"style": s, "through": th}), &c["out"], &format!("parseStyleToken {t}"));
        } else if c.get("token").is_some() {
            let th = c["through"].as_u64().map_or(1, |v| v as u8);
            let st = c["style"].as_str().unwrap_or("mitre");
            assert_eq!(style_token(st, th), c["token"].as_str().unwrap(), "styleToken {st} {th}");
        } else {
            assert_eq!(next_style(c["next"].as_str().unwrap()), c["out"].as_str().unwrap());
        }
    }
}
