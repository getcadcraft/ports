//! walls/square.js, the join solver (draw/wall_square.rs): every function on rooms, Ts, skewed and curved walls, with and without the
//! stored join record. Expected values come from the JavaScript (BimCraft 0.17.0), recorded in data/wall_square_oracle.json by:
//!   node tests/wall_square_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::wall_square as sq;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn v2(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn walls(j: &J) -> Vec<sq::SqWall> {
    j.as_array()
        .unwrap()
        .iter()
        .map(|w| sq::SqWall {
            guid: w["guid"].as_str().unwrap().into(),
            a: v2(&w["a"]),
            b: v2(&w["b"]),
            t: f(&w["t"]),
            bulge: f(&w["bulge"]),
            storey: w["storey"].as_f64(),
            joins: w.get("joins").filter(|x| !x.is_null()).map(|js| {
                js.as_array()
                    .unwrap()
                    .iter()
                    .map(|j| sq::SqJoin {
                        other: j["other"].as_str().unwrap().into(),
                        pos: j["pos"].as_str().unwrap().into(),
                        other_pos: j["otherPos"].as_str().unwrap().into(),
                        kind: j["kind"].as_str().unwrap().into(),
                    })
                    .collect()
            }),
            len: w["len"].as_f64(),
            ext_side: w["extSide"].as_str().unwrap().into(),
            join_off: None,
        })
        .collect()
}
fn plan_json(p: &sq::Plan) -> J {
    J::Array(p.items.iter().map(|(g, m)| json!([g, {"a": m.a, "b": m.b}])).collect())
}
fn s(v: &J) -> &str {
    v.as_str().unwrap()
}

#[test]
fn solver_agrees_with_the_javascript() {
    let d = load("wall_square_oracle.json");
    let scenes: Vec<(String, Vec<sq::SqWall>)> =
        d["scenes"].as_array().unwrap().iter().map(|x| (s(&x["name"]).to_string(), walls(&x["walls"]))).collect();
    let mut n = 0;
    let mut threw = 0;
    for c in d["cases"].as_array().unwrap() {
        let (scene, fun, a, want) = (s(&c[0]), s(&c[1]), &c[2], &c[3]);
        // the scene with this name and the same join mode (the name carries "+joins" for the stored record)
        let ws = &scenes.iter().find(|x| x.0 == scene).unwrap().1;
        let g = a[0].as_str().unwrap_or("");
        let wall = ws.iter().find(|x| x.guid == g);
        let got: Result<J, String> = match fun {
            "squareMove" => sq::square_move(ws, g, f(&a[1]), a.get(2).and_then(J::as_str)).map(|p| plan_json(&p)).map_err(|e| e.0),
            "squareUp" => sq::square_up(ws, g, f(&a[1])).map(|p| plan_json(&p)).map_err(|e| e.0),
            "offSquare" => sq::off_square(ws, g).map(|v| json!(v)).map_err(|e| e.0),
            "angleOf" => sq::angle_of(ws, g).map(|x| json!({"deg": x.deg, "to": x.to, "end": x.end.to_string()})).map_err(|e| e.0),
            "setAngle" => sq::set_angle(ws, g, f(&a[1])).map(|p| plan_json(&p)).map_err(|e| e.0),
            "lengthFrom" => Ok(json!(sq::length_from(ws, wall.unwrap(), s(&a[1])))),
            "setLength" => sq::set_length(ws, g, f(&a[1]), s(&a[2])).map(|p| plan_json(&p)).map_err(|e| e.0),
            "setLengthGrow" => sq::set_length_grow(ws, g, f(&a[1]), s(&a[2]), s(&a[3])).map(|p| plan_json(&p)).map_err(|e| e.0),
            "roomSize" => Ok(sq::room_size(ws, wall.unwrap(), s(&a[1]))
                .map_or(J::Null, |r| json!({"value": r.value, "opposite": r.opposite, "sign": r.sign}))),
            "setRoomSize" => sq::set_room_size(ws, g, f(&a[1]), s(&a[2])).map(|p| plan_json(&p)).map_err(|e| e.0),
            "oppositeWall" => Ok(sq::opposite_wall(ws, wall.unwrap()).map_or(J::Null, |w| json!(w.guid))),
            "fixedPoint" => Ok(json!(sq::fixed_point(wall.unwrap(), s(&a[1])))),
            "squareDistance" => Ok(json!(sq::square_distance(wall.unwrap(), v2(&a[1])))),
            "squareSnap" => Ok(sq::square_snap(ws, wall.unwrap(), v2(&a[1]), v2(&a[2]), 3.0, f(&a[3]))
                .map_or(J::Null, |p| json!({"p": p, "kind": "ortho"}))),
            "moveOutward" => sq::move_outward(ws, g, f(&a[1])).map(|p| plan_json(&p)).map_err(|e| e.0),
            "moveJoined" => {
                let moves: Vec<(String, [f64; 2])> = a[0].as_array().unwrap().iter().map(|m| (s(&m[0]).to_string(), v2(&m[1]))).collect();
                sq::move_joined(ws, &moves).map(|p| plan_json(&p)).map_err(|e| e.0)
            }
            other => panic!("unknown function {other}"),
        };
        let label = format!("{scene} {fun} {a}");
        match (got, want.get("threw").and_then(J::as_str)) {
            (Err(e), Some(t)) => {
                threw += 1;
                assert_eq!(e, t, "{label}");
            }
            (Err(e), None) => panic!("{label}: Rust threw {e}, the JavaScript did not"),
            (Ok(_), Some(t)) => panic!("{label}: the JavaScript threw {t}, Rust did not"),
            (Ok(g), None) => close(&g, &want["ok"], &label),
        }
        n += 1;
    }
    assert!(n > 3000 && threw > 50, "{n} cases, {threw} refusals");
}
