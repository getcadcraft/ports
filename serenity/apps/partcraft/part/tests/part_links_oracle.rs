//! part-free.js, part-links-read.js, part-refs-read.js and part-place.js (0.17.0) against the JS:
//! `node tests/part_links_oracle.mjs <partcraft-0.17.0>/app > tests/data/part_links_oracle.json` ran every function under node on good
//! and hostile inputs.

mod common;

use cc_part::import_place::{self as ip, Place};
use cc_part::{mesh_import, part_free as pf, part_links_read as pr, part_place as pp, part_refs_read as prr, vec as v};
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/part_links_oracle.json");

fn v3(x: &Value) -> [f64; 3] {
    [x[0].as_f64().unwrap_or(f64::NAN), x[1].as_f64().unwrap_or(f64::NAN), x[2].as_f64().unwrap_or(f64::NAN)]
}
fn pts(x: &Value) -> Vec<[f64; 3]> {
    x.as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default()
}
fn place_of(x: &Value) -> Place {
    Place::from_json(x).unwrap_or_else(ip::no_place)
}
fn opt(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}
fn err_of<T>(r: Result<T, mesh_import::MeshError>, f: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(x) => f(x),
        Err(e) => json!({"__err": e.key}),
    }
}
fn built_of(b: &Value) -> pp::Built {
    pp::Built {
        point: b.get("point").filter(|p| !p.is_null()).map(v3),
        plane: b.get("plane").filter(|p| !p.is_null()).map(|p| (v3(&p["o"]), v3(&p["n"]))),
    }
}
fn frame_of(f: &Value) -> v::Frame {
    v::Frame { o: v3(&f["o"]), x: v3(&f["x"]), y: [0.0; 3], n: v3(&f["n"]) }
}
fn feats() -> Vec<Value> {
    vec![json!({"id": "f1"}), json!({"id": "f2"}), json!({"id": "f3"})]
}

fn run(c: &Value) -> Value {
    let a = &c["args"];
    let name = c["name"].as_str().unwrap_or("");
    match c["op"].as_str().unwrap_or("") {
        "curve" => opt(pf::curve_through(&pts(a))),
        "rec" => {
            let rr = pf::read_record(a);
            let free = a.get("type").and_then(Value::as_str).is_some_and(|t| pf::FREE_TYPES.contains(&t));
            let mid = if free {
                let (cc, size) = pf::middle(rr.as_ref().unwrap_or(a));
                json!({"c": cc, "size": size})
            } else {
                Value::Null
            };
            json!([opt(rr), mid])
        }
        "const" if name == "FREE_TYPES" => json!(pf::FREE_TYPES),
        "const" if name == "srcOf" => pr::src_of(
            &json!({"file": "f", "hash": "0123456789abcdef", "at": "z", "size": 3.9, "place": {"r": 1}, "set": "f1"}),
            json!(["a"]),
            json!(["b"]),
        ),
        "const" if name == "srcOf minimal" => pr::src_of(&json!({"file": "f", "hash": "0123456789abcdef"}), json!([]), json!([])),
        "const" => json!([prr::MAX_FACES, prr::MAX_CURVES, prr::MAX_PTS]),
        "face" => opt(pf::record_of_face(&a["face"], &pts(&a["corners"]))),
        "fits" if name == "fits" => {
            let (rec, cs, size) = (&a["rec"], pts(&a["corners"]), a["size"].as_f64().unwrap_or(0.0));
            json!([
                pf::fits(rec, &cs, size, a["res"].as_f64().unwrap_or(64.0)),
                pf::fits(rec, &cs, size, f64::NAN),
                pf::fits(rec, &[[0.0, 0.0, 5.0]], size, 64.0),
                pf::fits(rec, &[[0.0, 0.0, 0.005]], 0.001, 64.0)
            ])
        }
        "fits" => json!([pf::fits(&a["rec"], &pts(&a["corners"]), 5.0, 64.0), pf::fits(&a["rec"], &[[1.0, 1.0, 1.0]], 5.0, 64.0)]),
        "link" => opt(pr::read_part_link(a)),
        "place" => opt(pr::read_place(Some(a))),
        "layout" if name == "readLayoutLinks" => Value::Array(pr::read_layout_links(Some(a), &feats())),
        "layout" if name == "readLayoutLinks not a list" => {
            let many = Value::Array(
                (0..60).map(|i| json!({"id": format!("k{i}"), "partLink": {"file": "f", "hash": "0123456789abcdef"}})).collect(),
            );
            json!([
                Value::Array(pr::read_layout_links(Some(a), &feats())),
                Value::Array(pr::read_layout_links(Some(&json!("x")), &feats())),
                pr::read_layout_links(Some(&many), &feats()).len()
            ])
        }
        "keys" => opt(pr::read_link_keys(&a["raw"], a["b"].as_u64().unwrap_or(0) as usize, a["s"].as_u64().unwrap_or(0) as usize)),
        "refs" => opt(prr::read_refs(a)),
        "picks" => {
            let r = prr::read_picks(a);
            if name == "readPicks 4" { json!(r.len()) } else { Value::Array(r) }
        }
        "basic" => {
            let p = if a.is_null() { None } else { Some(a) };
            json!([pp::basic_place(p).to_json(), pp::last_of(p).to_json()])
        }
        "from" if name == "placeFrom none" => pp::place_from(None, &built_of(&a["built"])).to_json(),
        "from" => {
            let p = if a["place"].is_null() { None } else { Some(&a["place"]) };
            let b = built_of(&a["built"]);
            json!({"p": pp::place_from(p, &b).to_json(), "m": pp::place_matrix(p, &b)})
        }
        "between" => {
            let (x, y) = (place_of(&a["a"]), place_of(&a["b"]));
            json!({"ab": pp::between(Some(&x), &y).to_json(), "none": pp::between(None, &y).to_json(), "same": [
                pp::same_place(Some(&x), Some(&x)), pp::same_place(Some(&x), Some(&y)), pp::same_place(None, Some(&x)),
                pp::same_place(Some(&x), Some(&Place { r: x.r, t: [1.0, 2.0, 3.0000001] })), pp::same_place(Some(&x), Some(&Place { r: x.r, t: [1.0, 2.0, 3.000000001] }))]})
        }
        "surf" => pp::move_surface(&a["s"], &place_of(&a["a"])),
        "mesh" if name == "moveMeshData round" => {
            let p = place_of(&a["p"]);
            err_of(pp::move_mesh_data(&a["m"], &p), |m| {
                let same = pp::move_mesh_data(&a["m"], &ip::no_place()).map(|x| x == a["m"]).unwrap_or(false);
                let tol = mesh_import::decode_mesh(&m).ok().and_then(|d| d.tol);
                json!([m, same, tol])
            })
        }
        "mesh" => err_of(pp::move_mesh_data(&a["m"], &place_of(&a["p"])), |m| m),
        "lref" => {
            let p = place_of(&a["p"]);
            err_of(pp::move_lref(&a["l"], &p), |m| {
                json!([m, pp::move_lref(&a["l"], &ip::no_place()).map(|x| x == a["l"]).unwrap_or(false)])
            })
        }
        "item" => {
            let p = place_of(&a["p"]);
            let k = a["k"].as_str().unwrap_or("");
            json!([pp::move_item(k, &a["it"], &p), pp::move_item(k, &a["it"], &ip::no_place())])
        }
        "sketchPlane" => {
            let fr = |o: [f64; 3], x: [f64; 3], n: [f64; 3]| v::Frame { o, x, y: [0.0; 3], n };
            let step = json!({"id": "f2", "planes": [{"o": [0, 0, 5], "n": [0, 0, 1]}]});
            json!([
                pp::sketch_plane(&fr([0.0, 0.0, 5.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), Some("f2"), Some(&step)),
                pp::sketch_plane(&fr([0.0, 0.0, 6.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), Some("f2"), Some(&step)),
                pp::sketch_plane(&fr([0.0, 0.0, 6.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]), None, None),
                pp::sketch_plane(&fr([1.0, 2.0, 3.0], [0.6, 0.8, 0.0], [0.0, 0.0, 1.0]), None, Some(&json!({"planes": []}))),
                pp::sketch_plane(
                    &fr([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                    Some("f9"),
                    Some(&json!({"planes": [{"o": [0, 0, 0], "n": [0, 1, 0]}]}))
                )
            ])
        }
        "layout" => {
            let mut part = a["part"].clone();
            pp::move_layout(&mut part, "k1", &place_of(&a["mv"]));
            part
        }
        "placed" => {
            let mut part = a["part"].clone();
            let (pa, pb) = (place_of(&a["a"]), place_of(&a["b"]));
            let placed = vec![
                ("f20".to_string(), pp::Placed { last: pb, lost: false }),
                ("k1".to_string(), pp::Placed { last: pa, lost: false }),
                ("k2".to_string(), pp::Placed { last: pa, lost: true }),
                ("zz".to_string(), pp::Placed { last: pa, lost: false }),
            ];
            pp::take_placed(&mut part, &placed);
            let mut lost_one = a["part2"].clone();
            pp::take_placed(&mut lost_one, &[("f20".to_string(), pp::Placed { last: pb, lost: true })]);
            pp::take_placed(&mut lost_one, &[]);
            json!([part, lost_one])
        }
        "items" => {
            let p = &a["part"];
            let f1 = pp::item_of(p, "f1") == Some(Ok(0));
            let k1 = pp::item_of(p, "k1") == Some(Err(0));
            let ids = |s: &str| json!(pp::set_of(p, s));
            let st = |l: &[&str]| pp::start_of(p, &l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            json!([
                f1,
                k1,
                pp::item_of(p, "f4").is_some().then_some(1),
                pp::item_of(p, "zz").is_some().then_some(1),
                ids("f1"),
                ids("f3"),
                ids("k1"),
                ids("nothing"),
                st(&["f2"]),
                st(&["k1"]),
                st(&["zz"]),
                st(&[]),
                pp::uses_link_place(p),
                pp::uses_link_place(&json!({"features": [{"partLink": {"place": {"move": [1, 0, 0]}}}]})),
                pp::uses_link_place(&json!({"features": []})),
                pp::uses_link_place(&json!({"features": [], "layoutLinks": [{"partLink": {}}]}))
            ])
        }
        "later" => {
            let p = &a["part"];
            let id = |r: Option<&Value>| r.map_or(Value::Null, |f| f["id"].clone());
            let pl = |o: Value| json!({"onto": o});
            json!([
                id(pp::later_step(p, &pl(json!({"point": {"kind": "ref", "feature": "f3"}})), 0)),
                id(pp::later_step(p, &pl(json!({"point": {"kind": "ref", "feature": "f3"}})), 3)),
                id(pp::later_step(p, &pl(json!({"plane": {"kind": "face", "feature": "f1", "face": "top"}})), 1)),
                id(pp::later_step(
                    p,
                    &pl(
                        json!({"plane": {"kind": "face", "name": "f2.top", "faces": ["f5.a", "zz"], "edge": {"feature": "f7"}, "face": {"name": "f8.x"}}})
                    ),
                    0
                )),
                id(pp::later_step(p, &pl(json!({"point": {"kind": "sketch", "sketch": "f9", "entity": "p"}})), 2)),
                id(pp::later_step(p, &json!({}), 0)),
                id(pp::later_step(p, &Value::Null, 0))
            ])
        }
        "apply" => {
            let mut p = a["part"].clone();
            let ids: Vec<String> =
                a["ids"].as_array().map(|x| x.iter().map(|s| s.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
            pp::apply_place(&mut p, &ids, if a["raw"].is_null() { None } else { Some(&a["raw"]) });
            p
        }
        other => json!(format!("unknown op {other}")),
    }
}

#[test]
fn part_links_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let name = format!("#{i} {} {}", c["op"], c["name"]);
        let Some(want) = c["out"].get("ok") else {
            // the JS threw (a TypeError on a malformed record, or its own message): only its own messages are compared
            if let Some(e) = c["out"].get("err").and_then(Value::as_str).filter(|e| e.contains("err.")) {
                let got = run(c);
                if got.get("__err").and_then(Value::as_str) != Some(e) {
                    bad.push(format!("{name}: JS threw {e}, Rust answered {got}"));
                }
            }
            continue;
        };
        let got = run(c);
        close(want, &got, &name, &mut bad);
    }
    assert!(cases.len() > 150, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
