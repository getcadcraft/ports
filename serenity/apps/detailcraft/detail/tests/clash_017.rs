//! clash.js of 0.17.0 (parts with copes and ends cut on a plane, shaped plates as prisms, the lines followed through thin overlaps, the pairs a weld or a
//! connection means to meet) against the JS run under node. Oracle data: tests/data/clash_017_oracle.json, made with
//! `node --import ./reg.mjs o_clash.mjs conn17_raw.json gusset17_raw.json clash_017_oracle.json` (o_clash.mjs imports model.js, build.js and clash.js of
//! DetailCraft 0.17.0; the two input files are the models of tests/conn_017.rs and tests/gusset_017.rs, and it adds a few of its own: crossing beams,
//! footings, mitred beams, braces).

mod common;

use cc_detail::build::build_017;
use cc_detail::clash::{Obb, SolidIndex, clash_check, depth_in, intended, obb_overlap, overlap_of, solids};
use cc_detail::model::read_model_json;
use common::{close, n};
use serde_json::Value;

fn v3(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}

#[test]
fn clashes_say_what_the_js_says() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/clash_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert!(cases.len() >= 100, "{}", cases.len());
    let (mut clashes, mut hits) = (0usize, 0usize);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        assert!(c.get("error").is_none(), "{name}: the JS failed");
        let Ok((state, _)) = read_model_json(c["text"].as_str().unwrap_or("")) else { panic!("{name}: read") };
        let built = build_017(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        for (key, tol) in [("clashes", 1.0), ("clashes05", 0.5)] {
            let r = clash_check(&state, &built, tol, None);
            let want = c[key].as_array().cloned().unwrap_or_default();
            assert_eq!(r.0.len(), want.len(), "{name} {key}: {} clashes vs {}", r.0.len(), want.len());
            for (g, w) in r.0.iter().zip(&want) {
                assert_eq!(g.a_part, w["aPart"].as_str().unwrap_or(""), "{name}");
                assert_eq!(g.b_part, w["bPart"].as_str().unwrap_or(""), "{name}");
                assert_eq!(&g.a, &w["a"], "{name}");
                assert_eq!(&g.b, &w["b"], "{name}");
                assert_eq!(if g.concrete { "concrete" } else { "steel" }, w["kind"].as_str().unwrap_or(""), "{name}");
                assert!(close(g.depth, n(&w["depth"])), "{name}: depth {} vs {}", g.depth, w["depth"]);
                for (x, y) in g.at.iter().zip(v3(&w["at"])) {
                    assert!(close(*x, y), "{name}: at");
                }
            }
            if key == "clashes" {
                clashes += want.len();
                assert_eq!(r.1, c["pairs"].as_u64().unwrap_or(0) as usize, "{name}: pairs");
                assert_eq!(r.2, c["checked"].as_u64().unwrap_or(0) as usize, "{name}: checked");
            }
        }
        let mut ok: Vec<String> = intended(state.list("connections"), &built).into_iter().collect();
        ok.sort();
        let want_ok: Vec<String> =
            c["intended"].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        // JS sorts by UTF-16 units, as the byte order of these ASCII ids is
        assert_eq!(ok, want_ok, "{name}: intended");
        let s = solids(&state, &built, None);
        let boxes: Vec<Obb> = s.iter().map(|q| q.bx).collect();
        let idx = SolidIndex::new(&boxes, 1000.0, 2.0).pairs();
        let mut probes = c["probes"].as_array().cloned().unwrap_or_default().into_iter();
        for (i, j) in idx.into_iter().take(60) {
            let (Some(a), Some(b)) = (s.get(i), s.get(j)) else { continue };
            if !obb_overlap(&a.bx, &b.bx, 1.0) {
                continue;
            }
            let Some(p) = probes.next() else { panic!("{name}: more pairs than the JS") };
            assert_eq!((a.id.as_str(), b.id.as_str()), (p["a"].as_str().unwrap_or(""), p["b"].as_str().unwrap_or("")), "{name}: pair");
            for (k, tol, step) in [("d", 1.0, 0.0), ("s", 1.0, 25.0), ("t", 1.0, 8.0), ("f", 0.2, 0.0)] {
                let g = overlap_of(a, b, tol, step, None);
                match (&g, p[k].is_null()) {
                    (None, true) => {}
                    (Some((d, at)), false) => {
                        hits += 1;
                        assert!(close(*d, n(&p[k]["depth"])), "{name} {k}: depth {d} vs {}", p[k]["depth"]);
                        for (x, y) in at.iter().zip(v3(&p[k]["at"])) {
                            assert!(close(*x, y), "{name} {k}: at");
                        }
                    }
                    _ => panic!("{name} {k}: {g:?} vs {}", p[k]),
                }
            }
        }
        assert!(probes.next().is_none(), "{name}: fewer pairs than the JS");
        for (q, d) in s.iter().take(8).zip(c["depths"].as_array().cloned().unwrap_or_default()) {
            let c0 = q.bx.c;
            assert!(close(depth_in(q, [c0[0] + 5.0, c0[1] + 3.0, c0[2] - 2.0]), n(&d[1])), "{name}: depth in {}", q.id);
            assert!(close(depth_in(q, c0), n(&d[2])), "{name}: depth in {} at the middle", q.id);
        }
    }
    assert!(clashes >= 20 && hits >= 100, "{clashes} clashes, {hits} deep points");
}
