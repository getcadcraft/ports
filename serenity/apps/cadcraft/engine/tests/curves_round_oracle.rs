//! curves_round.rs (curves/round.js: exactSolid, shapeSig, isPlanar, refineRound, findRim; CadCraft 0.17.0) against the
//! JavaScript. `tests/data/curves_round_oracle.json` was made by
//! `node curves_round_oracle.mjs <0.17.0 app dir> > data/curves_round_oracle.json` (cylinders, a plate with a round hole, a
//! moved corner, untagged and soft shapes, a cube, a kept figure that fits and one that does not).

use cc_engine::curves_round::*;
use cc_m3d::def::{Edge, Face};
use cc_m3d::omap::IdMap;
use cc_m3d::vec::P3;
use serde_json::Value;

const ORACLE: &str = include_str!("data/curves_round_oracle.json");

fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) => s.parse().unwrap_or(f64::NAN),
        v => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(x: f64, y: f64, what: &str) {
    assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}
fn p3(v: &Value) -> P3 {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
struct Shape {
    verts: IdMap<P3>,
    faces: IdMap<Face>,
    edges: IdMap<Edge>,
    cut: Option<ExactCut>,
}
fn shape(d: &Value) -> Shape {
    let mut verts = IdMap::new();
    for e in d["verts"].as_array().unwrap() {
        verts.set(n(&e[0]), p3(&e[1]));
    }
    let mut faces = IdMap::new();
    for e in d["faces"].as_array().unwrap() {
        let loops = e[1]["loops"].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(n).collect()).collect();
        faces.set(n(&e[0]), Face { loops, color: None, hidden: false });
    }
    let mut edges = IdMap::new();
    for e in d["edges"].as_array().unwrap() {
        let o = &e[1];
        edges.set(
            n(&e[0]),
            Edge {
                a: n(&o["a"]),
                b: n(&o["b"]),
                soft: o["soft"].as_bool().unwrap_or(false),
                curve: o["curve"].as_str().map(str::to_string),
                hidden: false,
            },
        );
    }
    let cut = d.get("exactCut").map(|c| ExactCut { v: n(&c["v"]), sig: c["sig"].as_str().unwrap().to_string() });
    Shape { verts, faces, edges, cut }
}
fn tris(s: &Shape) -> Vec<[P3; 3]> {
    let mut out = Vec::new();
    for f in s.faces.values() {
        let l = &f.loops[0];
        for i in 1..l.len() - 1 {
            out.push([*s.verts.get(l[0]).unwrap(), *s.verts.get(l[i]).unwrap(), *s.verts.get(l[i + 1]).unwrap()]);
        }
    }
    out
}

#[test]
fn matches_the_javascript() {
    let o: Vec<Value> = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(o.len(), 12);
    for c in &o {
        let name = c["name"].as_str().unwrap();
        let s = shape(&c["def"]);
        assert_eq!(shape_sig(&s.verts, &s.faces), c["sig"].as_str().unwrap(), "{name} sig");
        assert_eq!(is_planar(&s.verts, &s.faces, &s.edges), c["planar"].as_bool().unwrap(), "{name} planar");
        let ex = exact_solid(&s.verts, &s.faces, &s.edges, s.cut.as_ref());
        let want = &c["exact"];
        if want.is_null() {
            assert!(ex.is_none(), "{name}: expected none");
            continue;
        }
        let ex = ex.unwrap_or_else(|| panic!("{name}: none"));
        close(ex.volume, n(&want["volume"]), &format!("{name} volume"));
        match &want["area"] {
            Value::Null => assert!(ex.area.is_none(), "{name} area"),
            a => close(ex.area.unwrap(), n(a), &format!("{name} area")),
        }
        close(ex.bands, n(&want["bands"]), name);
        let wc = want["circles"].as_array().unwrap();
        assert_eq!(ex.circles.len(), wc.len(), "{name} circles");
        for (g, w) in ex.circles.iter().zip(wc) {
            for k in 0..3 {
                close(g.c[k], n(&w["c"][k]), &format!("{name} c"));
                close(g.axis[k], n(&w["axis"][k]), &format!("{name} axis"));
            }
            close(g.r, n(&w["r"]), name);
            close(g.n, n(&w["n"]), name);
        }
        if let Some(rims) = c.get("rims") {
            for (q, w) in ex.circles.iter().zip(rims.as_array().unwrap()) {
                let got = find_rim(&s.verts, q);
                let w: Vec<Vec<f64>> = w.as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(n).collect()).collect();
                assert_eq!(got, w, "{name} rims");
            }
            for (lv, w) in c["refined"].as_array().unwrap().iter().enumerate() {
                let r = refine_round(&tris(&s), &ex.circles, u32::try_from(lv + 1).unwrap());
                assert_eq!(r.len(), w["n"].as_u64().unwrap() as usize, "{name} refined {lv}");
                let sum: f64 = r.iter().flatten().flatten().sum();
                close(sum, n(&w["sum"]), &format!("{name} refined sum {lv}"));
                for (g, wv) in r.iter().take(2).zip(w["first"].as_array().unwrap()) {
                    for i in 0..3 {
                        for k in 0..3 {
                            close(g[i][k], n(&wv[i][k]), &format!("{name} refined first"));
                        }
                    }
                }
            }
        }
    }
}
