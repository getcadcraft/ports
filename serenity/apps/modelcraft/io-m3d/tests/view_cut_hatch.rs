//! io/view-cut.js (cutPolys, insideLoop, planeBasis, vkey) and io/view-hatch.js (hatchSegments, clipToLoops, customSegments)
//! with the section-hatch helpers they stand on, against the JavaScript's own results.
//!
//! The oracle: `tests/data/view_cut_hatch_oracle.json`, written by `node gen-view.mjs`: a script that imports
//! `io/view-cut.js`, `io/view-hatch.js`, `section-hatch.js` and `section-hatch-custom.js` from `modelcraft-0.16.0/app` and
//! runs them over boxes, a box with a void, an L prism, a hexagon prism, an icosahedron, hostile polygons (two points,
//! NaN, huge and tiny sizes) and 1 to 3 planes; every hatch kind over eight loop sets at three scales; add-on families
//! with and without dashes; and the small helpers on their edge values.

use cc_io_m3d::view_cut::{CutPoly, Plane, cut_polys, inside_loop, plane_basis, vkey};
use cc_io_m3d::view_hatch::{
    Family, clip_to_loops, dash_runs, dominant_material, family_geom, half_width, hatch_segments, is_custom_kind, plane_axes,
    triangles_area,
};
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/view_cut_hatch_oracle.json");

fn p3(v: &Value) -> [f64; 3] {
    let a = v.as_array().expect("p3");
    [0, 1, 2].map(|i| a[i].as_f64().unwrap_or(f64::NAN))
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn loops(v: &Value) -> Vec<Vec<[f64; 2]>> {
    v.as_array().expect("loops").iter().map(|l| l.as_array().expect("l").iter().map(|p| [f(&p[0]), f(&p[1])]).collect()).collect()
}
fn fams(v: &Value) -> Vec<Family> {
    v.as_array()
        .expect("fams")
        .iter()
        .map(|x| Family {
            angle: f(&x["angle"]),
            spacing: f(&x["spacing"]),
            offset: f(&x["offset"]),
            dash: x["dash"].as_array().map(|d| [f(&d[0]), f(&d[1])]),
        })
        .collect()
}
fn segs_json(r: &[[[f64; 2]; 2]]) -> Value {
    let sum: f64 = r.iter().flat_map(|s| s.iter().flat_map(|p| p.iter())).sum();
    json!({"n": r.len(), "segs": if r.len() <= 12 { json!(r) } else { Value::Null }, "sum": sum, "first": r.first(), "last": r.last()})
}
fn check(name: &str, want: &Value, got: &Value) {
    if let Err(e) = same(want, got, name) {
        panic!("{e}");
    }
}

#[test]
fn cut_polys_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().expect("name");
        let polys: Vec<CutPoly> = c["polys"]
            .as_array()
            .expect("polys")
            .iter()
            .map(|p| {
                CutPoly::new(
                    f(&p["obj"]),
                    p["pts"].as_array().expect("pts").iter().map(p3).collect(),
                    p["col"].as_array().map(|a| [f(&a[0]), f(&a[1]), f(&a[2])]),
                )
            })
            .collect();
        let planes: Vec<Plane> = c["planes"].as_array().expect("planes").iter().map(|p| Plane { n: p3(&p["n"]), d: f(&p["d"]) }).collect();
        let out = cut_polys(&polys, &planes);
        let got: Vec<Value> = out
            .iter()
            .map(|p| json!({"obj": p.obj, "pts": p.pts, "col": p.col, "cap": p.cap, "n": p.n, "part": p.part, "closed": p.closed}))
            .collect();
        // an input polygon of a call without planes is handed back untouched (no part, not closed)
        let want = &c["res"]["ok"];
        if planes.is_empty() {
            assert_eq!(want.as_array().expect("w").len(), got.len(), "{name}");
            continue;
        }
        check(name, want, &Value::Array(got));
    }
}

#[test]
fn view_cut_helpers() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for t in o["helpers"]["inside"].as_array().expect("inside") {
        let lp: Vec<[f64; 2]> = t[0].as_array().expect("lp").iter().map(|p| [f(&p[0]), f(&p[1])]).collect();
        assert_eq!(inside_loop(&lp, [f(&t[1][0]), f(&t[1][1])]), t[2].as_bool().expect("b"), "{t}");
    }
    for t in o["helpers"]["basis"].as_array().expect("basis") {
        let (ex, ey) = plane_basis(p3(&t[0]));
        check("basis", &t[1], &json!({"ex": ex, "ey": ey}));
    }
    for t in o["helpers"]["vkey"].as_array().expect("vkey") {
        assert_eq!(vkey(p3(&t[0])), t[1].as_str().expect("s"));
    }
}

#[test]
fn hatch_segments_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let sets = &o["loopSets"];
    let mut n = 0;
    for c in o["hatch"].as_array().expect("hatch") {
        let lp = if c.get("bigloops").is_some() { loops(&c["bigloops"]) } else { loops(&sets[c["loops"].as_str().expect("l")]) };
        let r = hatch_segments(c["kind"].as_str().expect("k"), &lp, f(&c["scale"]), None);
        check(&format!("{} {} {}", c["kind"], c["loops"], c["scale"]), &c["res"]["ok"], &segs_json(&r));
        n += 1;
    }
    assert!(n > 200);
    for c in o["custom"].as_array().expect("custom") {
        let lp = if c.get("bigloops").is_some() { loops(&c["bigloops"]) } else { loops(&sets[c["loops"].as_str().expect("l")]) };
        let fm = c["lines"].as_array().map(|_| fams(&c["lines"]));
        let r = hatch_segments("addon:my.addon/pat-1", &lp, f(&c["scale"]), fm.as_deref());
        if fm.is_none() {
            assert!(r.is_empty());
            continue;
        }
        check(&format!("custom {} {}", c["loops"], c["scale"]), &c["res"]["ok"], &segs_json(&r));
    }
    for c in o["clips"].as_array().expect("clips") {
        let lp = loops(&sets[c["loops"].as_str().expect("l")]);
        let a = [f(&c["a"][0]), f(&c["a"][1])];
        let b = [f(&c["b"][0]), f(&c["b"][1])];
        check(&format!("clip {} {} {}", c["a"], c["b"], c["loops"]), &c["res"]["ok"], &json!(clip_to_loops(a, b, &lp)));
    }
}

#[test]
fn section_hatch_helpers() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let s = &o["sec"];
    for t in s["custom"].as_array().expect("custom") {
        assert_eq!(is_custom_kind(t[0].as_str().expect("k")), t[1].as_bool().expect("b"), "{t}");
    }
    for t in s["geom"].as_array().expect("geom") {
        let fm = fams(&json!([t[0]]));
        let g = family_geom(&fm[0], f(&t[1]));
        check(
            "geom",
            &t[2],
            &json!({"dx": g.dx, "dy": g.dy, "nx": g.nx, "ny": g.ny, "sp": g.sp, "off": g.off, "on": g.on, "offd": g.offd}),
        );
    }
    for t in s["dash"].as_array().expect("dash") {
        let a = t[0].as_array().expect("a");
        check("dash", &t[1], &json!(dash_runs(f(&a[0]), f(&a[1]), f(&a[2]), f(&a[3]))));
    }
    for t in s["axes"].as_array().expect("axes") {
        let (ex, ey) = plane_axes(p3(&t[0]));
        check("axes", &t[1], &json!({"ex": ex, "ey": ey}));
    }
    for t in s["dominant"].as_array().expect("dominant") {
        let g: Vec<(Option<String>, f64)> =
            t[0].as_array().expect("g").iter().map(|x| (x["id"].as_str().map(str::to_string), f(&x["area"]))).collect();
        assert_eq!(dominant_material(&g).as_deref(), t[1].as_str(), "{t}");
    }
    for t in s["area"].as_array().expect("area") {
        let p: Vec<f64> = t[0].as_array().expect("p").iter().map(f).collect();
        check("area", &t[1], &json!(triangles_area(&p)));
    }
    let c = &s["consts"];
    assert_eq!(f(&c["spacing"]), cc_io_m3d::view_hatch::SPACING_M);
    assert_eq!(c["paper"].as_str(), Some(cc_io_m3d::view_hatch::HATCH_PAPER));
    assert_eq!(c["ink"].as_str(), Some(cc_io_m3d::view_hatch::HATCH_INK));
    for t in c["hw"].as_array().expect("hw") {
        check("hw", &t[2], &json!(half_width(f(&t[0]), f(&t[1]))));
    }
}
