//! site3d-clip.js (0.17.0) `clipBuilder`, `inRing`, `split` against the module run under Node (see tests/oracle_js_w4_v3/cl_oracle.mjs).
mod oracle_util;
use cc_civil::site3d_clip::{ClipBuilder, Sink, V, in_ring, split};
use cc_civil::site3d_landscape::{Builder, Owner};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn a3(v: &Value) -> [f64; 3] {
    let g = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn owners(b: &Builder) -> Value {
    let m = b.done("k", "n");
    json!({
        "positions": m.positions, "normals": m.normals, "colors": m.colors, "indices": m.indices,
        "owners": m.owners.iter().map(|o| {
            let mut x = json!({ "kind": o.kind });
            if let Some(i) = &o.id {
                x["id"] = i.clone();
            }
            if let Some(n) = &o.name {
                x["name"] = n.clone();
            }
            x
        }).collect::<Vec<_>>(),
        "triOwner": m.tri_owner,
    })
}

#[test]
fn clip_builder_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_clip_oracle.json")).expect("oracle json");
    for (n, c) in o["cases"].as_array().expect("cases").iter().enumerate() {
        let rings: Vec<Vec<[f64; 2]>> = c["rings"]
            .as_array()
            .expect("rings")
            .iter()
            .map(|r| r.as_array().expect("ring").iter().map(|p| [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)]).collect())
            .collect();
        let mut base = Builder::new();
        {
            let mut cb = ClipBuilder::new(&mut base, &rings);
            for op in c["ops"].as_array().expect("ops") {
                match op[0].as_str().unwrap_or("") {
                    "o" => cb.owner(Owner {
                        kind: op[1]["kind"].as_str().unwrap_or("").into(),
                        id: op[1].get("id").cloned(),
                        name: op[1].get("name").cloned(),
                    }),
                    "v" => {
                        cb.vert(a3(&op[1]), a3(&op[2]), a3(&op[3]));
                    }
                    "t" => {
                        cb.tri(op[1].as_u64().unwrap_or(0) as u32, op[2].as_u64().unwrap_or(0) as u32, op[3].as_u64().unwrap_or(0) as u32)
                    }
                    "b" => cb.body(),
                    "d" => cb.end_body(),
                    _ => {}
                }
            }
        }
        assert_same(&c["out"], &owners(&base), &format!("case {n}"));
    }
}

#[test]
fn in_ring_and_split_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_clip_oracle.json")).expect("oracle json");
    let ring = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    for q in o["inRing"].as_array().expect("inRing") {
        let (x, y) = (q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0));
        assert_eq!(in_ring(x, y, &ring), q[2].as_bool().unwrap_or(false), "({x}, {y})");
    }
    let mk = |p: [f64; 3], c: [f64; 3]| V { p, n: [0.0, 0.0, 1.0], c };
    let poly = [
        mk([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        mk([4.0, 0.0, 2.0], [0.0, 1.0, 0.0]),
        mk([4.0, 4.0, 4.0], [0.0, 0.0, 1.0]),
        mk([0.0, 4.0, 6.0], [1.0, 1.0, 1.0]),
    ];
    let parts = split(&poly, &|p: &[f64; 3]| p[0] - 1.5);
    let got: Vec<Value> = parts.iter().map(|q| Value::Array(q.iter().map(|v| json!({ "p": v.p, "n": v.n, "c": v.c })).collect())).collect();
    assert_same(&o["split"], &Value::Array(got), "split");
}
