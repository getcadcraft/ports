//! walls_tools.rs (walls-tools.js; CadCraft 0.17.0) against the JavaScript. `tests/data/walls_tools_oracle.json` was made by
//! `node walls_tools_oracle.mjs > walls_tools_oracle.json` (the module's own helpers, reached through a loader hook, on ten walls
//! built with the wall model of plan2d/walls.js, with lines and polylines, and hostile points).

use cc_cad_geom::walls_joins::{Pt, Rec, Wall};
use cc_cad_geom::walls_tools::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/walls_tools_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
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
        // a NaN is null in the port's JSON and "NaN" in the oracle's
        (Value::Null, Value::String(y)) if y == "NaN" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}
fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) => s.parse().unwrap_or(f64::NAN),
        v => v.as_f64().unwrap(),
    }
}
fn pt(v: &Value) -> Pt {
    Pt { x: f(&v["x"]), y: f(&v["y"]) }
}
fn wall_of(v: &Value) -> Wall {
    let g = v["g"].as_str().unwrap();
    Wall {
        id: f(&v["id"]),
        g: Some(g.to_string()),
        a: pt(&v["a"]),
        b: pt(&v["b"]),
        t: f(&v["t"]),
        jo: v["jo"].as_str().unwrap().to_string(),
        jn: arr(&v["jn"])
            .iter()
            .map(|r| Rec {
                o: r["o"].as_str().unwrap().into(),
                me: r["me"].as_str().unwrap().into(),
                ot: r["ot"].as_str().unwrap().into(),
                k: r["k"].as_str().unwrap().into(),
                st: None,
                th: None,
            })
            .collect(),
        h: None,
    }
}
fn tool_walls(o: &Value) -> Vec<ToolWall> {
    arr(&o["models"]).iter().map(|m| ToolWall { wall: wall_of(m), ops: arr(&m["ops"]).clone() }).collect()
}

#[test]
fn helpers_match_the_javascript() {
    let o = oracle();
    let walls = tool_walls(&o);
    for j in arr(&o["jo"]) {
        let (a, b) = if j.get("none").is_some() { (false, false) } else { (j["a"].as_bool().unwrap(), j["b"].as_bool().unwrap()) };
        assert_eq!(jo_string(a, b), j["r"].as_str().unwrap());
    }
    for l in arr(&o["libWall"]) {
        let w = if l["id"] == json!(0) {
            Wall {
                id: 12.0,
                g: Some(String::new()),
                a: Pt { x: 1.0, y: 2.0 },
                b: Pt { x: 3.0, y: 4.0 },
                t: 5.0,
                jo: "ab".into(),
                jn: vec![],
                h: None,
            }
        } else {
            walls.iter().find(|x| x.wall.id == f(&l["id"])).unwrap().wall.clone()
        };
        let r = lib_wall(&w, f(&l["k"]));
        same(
            &json!({"guid": r.guid, "a": r.a, "b": r.b, "t": r.t, "bulge": 0, "joinOff": {"a": r.join_off[0], "b": r.join_off[1]}}),
            &l["r"],
            "libWall",
        );
    }
    for c in arr(&o["wallAt"]) {
        let got = wall_at(&walls, pt(&c["p"]), f(&c["reach"])).map(|i| walls[i].wall.id);
        assert_eq!(got, c["r"].as_f64(), "wallAt {c}");
    }
    for c in arr(&o["openings"]) {
        let w = walls.iter().find(|x| x.wall.id == f(&c["id"])).unwrap();
        let got: Vec<Value> = openings_of(w, 2.0).iter().map(|x| json!({"guid": x.guid, "offset": x.offset, "width": x.width})).collect();
        same(&Value::Array(got), &c["r"], "openings");
    }
    for c in arr(&o["corner"]) {
        let got = match corner_near(&walls, pt(&c["p"])) {
            Err(e) => json!({"err": e}),
            Ok(k) => {
                json!({"w": walls[k.w].wall.id, "end": k.end.to_string(), "o": walls[k.o].wall.id, "oend": k.oend.to_string(), "rec": {"o": k.rec.o, "me": k.rec.me, "ot": k.rec.ot, "k": k.rec.k}})
            }
        };
        same(&got, &c["r"], &format!("corner {}", c["p"]));
    }
    for c in arr(&o["dimEnd"]) {
        let got = opening_at_dim_end(&walls, pt(&c["p"]), pt(&c["dir"]), f(&c["reach"]))
            .map(|h| json!({"id": walls[h.wall].wall.id, "i": h.i, "s": h.s}))
            .unwrap_or(Value::Null);
        same(&got, &c["r"], &format!("dimEnd {c}"));
    }
    for c in arr(&o["slide"]) {
        let w = walls.iter().find(|x| x.wall.id == f(&c["id"])).unwrap();
        let got = match slide_opening(w, c["i"].as_u64().unwrap() as usize, pt(&c["dir"]), f(&c["shift"])) {
            Ok(ops) => Value::Array(ops),
            Err(e) => json!(e),
        };
        same(&got, &c["r"], &format!("slide {c}"));
    }
}

#[test]
fn lines_match_the_javascript() {
    let o = oracle();
    let space = arr(&o["lines"]["space"]);
    let model_of = |e: &Value| -> Option<Wall> {
        let id = e.get("xd").map(|_| f(&e["id"]))?;
        o["models"].as_array()?.iter().find(|m| f(&m["id"]) == id).map(wall_of)
    };
    for c in arr(&o["lines"]["r"]) {
        let got = lines_in(space, f(&c["k"]), c["walls"].as_bool().unwrap(), &model_of);
        let got: Vec<Value> = got.iter().map(|l| json!({"a": l.a, "b": l.b, "bulge": l.bulge, "id": l.id})).collect();
        same(&Value::Array(got), &c["r"], &format!("lines {} {}", c["k"], c["walls"]));
    }
}
