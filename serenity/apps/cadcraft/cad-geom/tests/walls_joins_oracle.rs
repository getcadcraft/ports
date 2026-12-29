//! walls_joins.rs (walls-joins.js and walls/joins.js; CadCraft 0.17.0) against the JavaScript. `tests/data/walls_joins_oracle.json`
//! was made by `node walls_joins_oracle.mjs > walls_joins_oracle.json` (unit factors, guids from a fixed byte source, the join rules
//! over walls that touch, cross, curve or refuse joins, and the drawing-level functions on a house of ten walls on two floors).

use cc_cad_geom::walls_joins::*;
use serde_json::{Value, json};
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/walls_joins_oracle.json");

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
    Wall {
        id: f(&v["id"]),
        g: v.get("g").and_then(Value::as_str).map(str::to_string),
        a: pt(&v["a"]),
        b: pt(&v["b"]),
        t: f(&v["t"]),
        jo: v.get("jo").and_then(Value::as_str).unwrap_or("").to_string(),
        jn: v.get("jn").and_then(Value::as_array).map(|l| l.iter().map(rec_of).collect()).unwrap_or_default(),
        h: v.get("h").and_then(Value::as_array).cloned(),
    }
}
fn rec_of(v: &Value) -> Rec {
    Rec {
        o: v["o"].as_str().unwrap().to_string(),
        me: v["me"].as_str().unwrap().to_string(),
        ot: v["ot"].as_str().unwrap().to_string(),
        k: v["k"].as_str().unwrap().to_string(),
        st: v.get("st").and_then(Value::as_str).map(str::to_string),
        th: v.get("th").and_then(Value::as_f64),
    }
}
fn walls_of(v: &Value) -> Vec<Wall> {
    arr(v).iter().map(wall_of).collect()
}
fn rec_json(r: &Rec) -> Value {
    let mut o = json!({"o": r.o, "me": r.me, "ot": r.ot, "k": r.k});
    if let Some(s) = &r.st {
        o["st"] = json!(s);
        if let Some(t) = r.th {
            o["th"] = json!(t);
        }
    }
    o
}
fn wall_json(w: &Wall) -> Value {
    let mut o = json!({"id": w.id, "a": {"x": w.a.x, "y": w.a.y}, "b": {"x": w.b.x, "y": w.b.y}, "t": w.t, "jn": w.jn.iter().map(rec_json).collect::<Vec<_>>()});
    if let Some(g) = &w.g {
        o["g"] = json!(g);
    }
    if !w.jo.is_empty() {
        o["jo"] = json!(w.jo);
    }
    if let Some(h) = &w.h {
        o["h"] = json!(h);
    }
    o
}
fn walls_json(l: &[Wall]) -> Value {
    Value::Array(l.iter().map(wall_json).collect())
}
fn ids(v: &[f64]) -> Value {
    json!(v)
}
/// The byte source the oracle used: call n gives byte i = (n·37 + i·11 + 5) & 255.
fn guid_source() -> impl FnMut() -> String {
    let mut n = 0u32;
    move || {
        n += 1;
        let mut b = [0u8; 12];
        for (i, x) in b.iter_mut().enumerate() {
            *x = ((n * 37 + i as u32 * 11 + 5) & 255) as u8;
        }
        new_guid(&b)
    }
}
fn row_of_json(v: &Value) -> Row {
    Row {
        guid: v["guid"].as_str().unwrap().to_string(),
        a: [f(&v["a"][0]), f(&v["a"][1])],
        b: [f(&v["b"][0]), f(&v["b"][1])],
        t: v.get("t").map_or(0.0, f),
        bulge: f(&v["bulge"]),
        join_off: [v["joinOff"]["a"].as_bool().unwrap(), v["joinOff"]["b"].as_bool().unwrap()],
    }
}
fn join_json(j: &Join) -> Value {
    json!({"key": j.key, "a": {"guid": j.a.guid, "pos": j.a.pos}, "b": {"guid": j.b.guid, "pos": j.b.pos}, "kind": j.kind})
}
fn join_of(v: &Value) -> Join {
    Join {
        key: v["key"].as_str().unwrap().into(),
        a: End { guid: v["a"]["guid"].as_str().unwrap().into(), pos: v["a"]["pos"].as_str().unwrap().into() },
        b: End { guid: v["b"]["guid"].as_str().unwrap().into(), pos: v["b"]["pos"].as_str().unwrap().into() },
        kind: v["kind"].as_str().unwrap().into(),
    }
}

#[test]
fn units_guids_rows_and_rules_match_the_javascript() {
    let o = oracle();
    for u in arr(&o["units"]) {
        let (l, un) = if u.get("none").is_some() { (None, None) } else { (u["lunits"].as_f64(), u["units"].as_str()) };
        assert_eq!(units_to_mm(l, un), f(&u["r"]), "{u}");
    }
    let mut src = guid_source();
    let got: Vec<Value> = (0..5).map(|_| json!(src())).collect();
    assert_eq!(Value::Array(got), o["guids"]);
    for r in arr(&o["rows"]) {
        let w = wall_of(&r["w"]);
        let row = row_of(&w, 25.4);
        same(
            &json!({"guid": row.guid, "id": w.id, "a": row.a, "b": row.b, "t": row.t, "bulge": 0, "joinOff": {"a": row.join_off[0], "b": row.join_off[1]}}),
            &r["r"],
            "row",
        );
    }
    for d in arr(&o["derive"]) {
        let rows: Vec<Row> = arr(&d["rows"]).iter().map(row_of_json).collect();
        let got: Vec<Value> = derive_joins(&rows, f(&d["tol"])).iter().map(join_json).collect();
        same(&Value::Array(got), &d["r"], &format!("derive {}", d["rows"]));
    }
    for r in arr(&o["reconcile"]) {
        let derived: Vec<Join> = arr(&r["derived"]).iter().map(join_of).collect();
        let stored: Vec<Join> = arr(&r["stored"]).iter().map(join_of).collect();
        let (add, remove) = reconcile(&derived, &stored);
        same(
            &json!({"add": add.iter().map(join_json).collect::<Vec<_>>(), "remove": remove.iter().map(join_json).collect::<Vec<_>>()}),
            &r["r"],
            "reconcile",
        );
    }
    for r in arr(&o["index"]) {
        let recs: Vec<Join> = arr(&r["recs"]).iter().map(join_of).collect();
        let got: Vec<Value> = joins_index(&recs)
            .iter()
            .map(|(g, l)| {
                json!([
                    g,
                    l.iter()
                        .map(|x| json!({"other": x.other, "pos": x.pos, "otherPos": x.other_pos, "kind": x.kind, "key": x.key}))
                        .collect::<Vec<_>>()
                ])
            })
            .collect();
        same(&Value::Array(got), &r["r"], "index");
    }
    for k in arr(&o["keys"]) {
        let a = End { guid: k["g1"].as_str().unwrap().into(), pos: k["p1"].as_str().unwrap().into() };
        let b = End { guid: k["g2"].as_str().unwrap().into(), pos: k["p2"].as_str().unwrap().into() };
        assert_eq!(join_key(&a, &b), k["r"].as_str().unwrap());
    }
    for k in arr(&o["kinds"]) {
        assert_eq!(kind_of(k["p"].as_str().unwrap(), k["q"].as_str().unwrap()), k["r"].as_str().unwrap());
    }
}

fn floor_of(id: f64) -> String {
    match id as i64 {
        1..=5 | 8..=10 => "L1".into(),
        6 | 7 => "L2".into(),
        _ => String::new(),
    }
}
fn pre_map(v: &Value) -> HashMap<u64, Wall> {
    arr(v).iter().map(wall_of).map(|w| (w.id.to_bits(), w)).collect()
}

#[test]
fn adopting_and_refreshing_joins_match_the_javascript() {
    let o = oracle();
    for c in arr(&o["adopt"]) {
        let mut cur = walls_of(&c["in"]);
        let mut g = guid_source();
        let t = adopt_joins(&mut cur, &pre_map(&c["pre"]), f(&c["k"]), &floor_of, &mut g);
        same(&ids(&t), &c["touched"], &format!("adopt {} touched", c["name"]));
        same(&walls_json(&cur), &c["r"], &format!("adopt {}", c["name"]));
    }
    for c in arr(&o["refresh"]) {
        let mut cur = walls_of(&c["in"]);
        let subjects: Vec<f64> = arr(&c["subjects"]).iter().map(f).collect();
        let t = refresh_joins(&mut cur, &subjects, &floor_of, 1.0);
        same(&ids(&t), &c["touched"], &format!("refresh {} touched", c["name"]));
        same(&walls_json(&cur), &c["r"], &format!("refresh {}", c["name"]));
    }
}

#[test]
fn guids_pruning_and_styles_match_the_javascript() {
    let o = oracle();
    for c in arr(&o["guard"]) {
        let mut cur = walls_of(&c["in"]);
        let mut g = guid_source();
        let t = match c["fn"].as_str().unwrap() {
            "dedupe" => {
                let news: Vec<f64> = arr(&c["isNew"]).iter().map(f).collect();
                dedupe_guids(&mut cur, &|id| news.contains(&id), &mut g)
            }
            "give" => give_guids(&mut cur, &mut g),
            _ => prune_joins(&mut cur),
        };
        same(&ids(&t), &c["touched"], &format!("{} touched", c["fn"]));
        same(&walls_json(&cur), &c["r"], &format!("{} {}", c["fn"], c["isNew"]));
    }
    for c in arr(&o["mirror"]) {
        let mut cur = walls_of(&c["in"]);
        let drivers: Vec<f64> = arr(&c["drivers"]).iter().map(f).collect();
        let t = mirror_styles(&mut cur, &drivers);
        same(&ids(&t), &c["touched"], &format!("mirror {} touched", c["drivers"]));
        same(&walls_json(&cur), &c["r"], &format!("mirror {}", c["drivers"]));
    }
}

#[test]
fn joined_rows_and_changes_match_the_javascript() {
    let o = oracle();
    let j = &o["joined"];
    let cur = walls_of(&j["in"]);
    for p in arr(&j["pairs"]) {
        assert_eq!(joined(&cur, f(&p[0]), f(&p[1])), p[2].as_bool().unwrap(), "{p}");
    }
    for p in arr(&j["of"]) {
        let w = match &p[0] {
            Value::String(_) => Wall {
                id: 0.0,
                g: None,
                a: Pt { x: 0.0, y: 0.0 },
                b: Pt { x: 0.0, y: 0.0 },
                t: 0.0,
                jo: String::new(),
                jn: vec![],
                h: None,
            },
            id => cur.iter().find(|w| w.id == f(id)).unwrap().clone(),
        };
        let got: Vec<f64> = joined_of(&cur, &w).iter().map(|i| cur[*i].id).collect();
        same(&json!(got), &p[1], &format!("joinedOf {}", p[0]));
    }
    let floor_id = |id: f64| Some(floor_of(id)).filter(|s| !s.is_empty());
    let pre = pre_map(&o["square_in"]["pre"]);
    for s in arr(&o["square"]) {
        let k = f(&s["k"]);
        let none = HashMap::new();
        let rows = square_rows(&cur, &floor_id, s["floor"].as_str(), k, if s["usePre"].as_bool().unwrap() { &pre } else { &none });
        let got: Vec<Value> = rows
            .iter()
            .map(|r| {
                json!({"guid": r.guid, "id": r.id, "a": r.a, "b": r.b, "t": r.t, "bulge": 0, "storey": r.storey,
                    "joins": r.joins.iter().map(|x| json!({"other": x.other, "pos": x.pos, "otherPos": x.other_pos, "kind": x.kind, "key": x.key})).collect::<Vec<_>>()})
            })
            .collect();
        let want: Vec<Value> = arr(&s["r"])
            .iter()
            .map(|r| {
                let mut r = r.clone();
                r["bulge"] = json!(0);
                r
            })
            .collect();
        same(&Value::Array(got), &Value::Array(want), &format!("square {}", s["floor"]));
    }
    for c in arr(&o["change"]) {
        let q = &c["c"];
        let ch = Change { a0: pt(&q["a0"]), b0: pt(&q["b0"]), a1: pt(&q["a1"]), b1: pt(&q["b1"]) };
        let got = match kind_of_change(&ch) {
            ChangeKind::None => json!({"kind": "none"}),
            ChangeKind::Move { dx, dy } => json!({"kind": "move", "d": {"x": dx, "y": dy}}),
            ChangeKind::Length { fixed_start } => json!({"kind": "length", "fixed": if fixed_start { "start" } else { "end" }}),
            ChangeKind::Other => json!({"kind": "other"}),
        };
        same(&got, &c["r"], &format!("change {q}"));
    }
}
