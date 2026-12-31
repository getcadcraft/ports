//! The lazy CSG tree on repeated unions (`to_leaf`'s collapse) against manifold-3d 3.5.4's wasm: `tests/lazy_chain_oracle.mjs` writes
//! `tests/lazy_chain.json` (small programs on named handles and the digest of every mesh they read). The same programs run here, a
//! `delete` being a drop of the handle: the wasm folds a node into its parent only when nothing else holds it, so the triangle
//! counts differ between programs that build the same solid but let go of their handles differently.

use std::collections::HashMap;

use cc_manifold::Manifold;
use serde_json::Value;

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn v3(v: &Value) -> [f64; 3] {
    let n = nums(v);
    [n[0], n[1], n[2]]
}
fn close(a: f64, b: f64, rel: f64) -> bool {
    a == b || (a - b).abs() <= rel * (1.0 + b.abs())
}

fn digest(m: &Manifold) -> [f64; 6] {
    let g = m.get_mesh();
    let a: f64 = g.vert_properties.iter().enumerate().map(|(i, x)| f64::from(*x) * ((i % 7) + 1) as f64).sum();
    let b: f64 = g.tri_verts.iter().enumerate().map(|(i, x)| f64::from(*x) * ((i % 5) + 1) as f64).sum();
    [m.num_tri() as f64, m.num_vert() as f64, m.volume(), m.surface_area(), a, b]
}

fn run(prog: &[Value]) -> Vec<[f64; 6]> {
    let mut h: HashMap<String, Manifold> = HashMap::new();
    let mut reads = Vec::new();
    let get = |h: &HashMap<String, Manifold>, k: &Value| h.get(k.as_str().unwrap()).unwrap().clone();
    for s in prog {
        let id = s["id"].as_str().unwrap_or("").to_string();
        match s["op"].as_str().unwrap() {
            "make" => {
                let size = nums(&s["size"]);
                let center = s["center"].as_bool().unwrap_or(false);
                let mut m = match s["kind"].as_str().unwrap() {
                    "cube" => Manifold::cube([size[0], size[1], size[2]], center),
                    "sphere" => Manifold::sphere(size[0], size[1] as i32),
                    _ => Manifold::cylinder(size[0], size[1], size[2], size[3] as i32, center),
                };
                if s.get("r").is_some() {
                    let r = v3(&s["r"]);
                    m = m.rotate(r[0], r[1], r[2]);
                }
                if s.get("t").is_some() {
                    m = m.translate(v3(&s["t"]));
                }
                h.insert(id, m);
            }
            "add" => {
                let m = h[s["a"].as_str().unwrap()].add(&h[s["b"].as_str().unwrap()]);
                h.insert(id, m);
            }
            "sub" => {
                let m = h[s["a"].as_str().unwrap()].subtract(&h[s["b"].as_str().unwrap()]);
                h.insert(id, m);
            }
            "int" => {
                let m = h[s["a"].as_str().unwrap()].intersect(&h[s["b"].as_str().unwrap()]);
                h.insert(id, m);
            }
            "translate" => {
                let m = h[s["a"].as_str().unwrap()].translate(v3(&s["t"]));
                h.insert(id, m);
            }
            "union" => {
                let list: Vec<Manifold> = s["list"].as_array().unwrap().iter().map(|k| get(&h, k)).collect();
                h.insert(id, Manifold::union(&list));
            }
            "del" => {
                h.remove(&id);
            }
            "mesh" => reads.push(digest(&h[&id])),
            other => panic!("op {other}"),
        }
    }
    reads
}

#[test]
fn repeated_unions_match_the_wasm() {
    let cases: Value = serde_json::from_str(include_str!("lazy_chain.json")).expect("oracle json");
    let mut bad = Vec::new();
    let mut n = 0;
    for c in cases.as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        let got = run(c["prog"].as_array().unwrap());
        let want = c["want"].as_array().unwrap();
        let mut why = Vec::new();
        if got.len() != want.len() {
            why.push(format!("{} reads != {}", got.len(), want.len()));
        } else {
            for (k, (g, w)) in got.iter().zip(want).enumerate() {
                let f = |key: &str| w[key].as_f64().unwrap_or(f64::NAN);
                if g[0] != f("numTri") || g[1] != f("numVert") {
                    why.push(format!("read {k}: {} tri / {} vert != {} / {}", g[0], g[1], f("numTri"), f("numVert")));
                } else if !close(g[2], f("volume"), 1e-9)
                    || !close(g[3], f("area"), 1e-9)
                    || !close(g[4], f("vsum"), 1e-6)
                    || g[5] != f("tsum")
                {
                    why.push(format!(
                        "read {k}: volume {} area {} vsum {} tsum {} vs {} {} {} {}",
                        g[2],
                        g[3],
                        g[4],
                        g[5],
                        f("volume"),
                        f("area"),
                        f("vsum"),
                        f("tsum")
                    ));
                }
            }
        }
        if why.is_empty() {
            n += 1;
        } else {
            bad.push(format!("{name}: {}", why.join("; ")));
        }
    }
    assert!(bad.is_empty(), "{n} matched; mismatches:\n{}", bad.join("\n"));
    assert!(n >= 50);
}
