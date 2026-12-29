//! shapes-shelf-stud.js (0.17.0) and the stud recipes of shapes-shelf.js against the JS under node. Oracle data:
//! tests/data/stud_oracle.json, made with `JSAPP=<ModelCraft 0.17.0 folder> node stud_oracle.mjs > stud_oracle.json`. Every expected
//! value is what the JS returned: the plans, the meshes (small ones point for point, large ones by digest), `clampSizes`,
//! `defaultSizes` and `wholeScaled` of the four stud recipes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::HashMap;

use cc_m3d::shapeshelf::Shape;
use cc_m3d::shelf_stud::*;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/stud_oracle.json")).unwrap()
}
fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn map_of(v: &Value) -> HashMap<String, f64> {
    v.as_object().unwrap().iter().map(|(k, x)| (k.clone(), f(x))).collect()
}
/// `pieceSizes(p)`: the brick's defaults (hollow 0) with the given sizes over them.
fn sizes_of(v: &Value) -> StudSizes {
    let mut m = HashMap::new();
    for (k, x) in map_of(v) {
        m.insert(k, x);
    }
    let d = StudSizes::default();
    let mut all: HashMap<String, f64> = [
        ("kind", d.kind),
        ("nx", d.nx),
        ("ny", d.ny),
        ("plates", d.plates),
        ("fit", d.fit),
        ("bscale", d.bscale),
        ("pitch", d.pitch),
        ("plateh", d.plateh),
        ("studd", d.studd),
        ("studh", d.studh),
        ("swall", d.swall),
        ("hollow", d.hollow),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_string(), *v))
    .collect();
    all.extend(m);
    StudSizes::from_map(&all)
}
fn same_map(got: &HashMap<String, f64>, want: &Value, at: &str) {
    let w = want.as_object().unwrap();
    assert_eq!(got.len(), w.len(), "{at}: keys {got:?} vs {want}");
    for (k, x) in w {
        let g = got.get(k).copied().unwrap_or(f64::NAN);
        assert!(close(g, f(x)), "{at}: {k}: {g} vs {x}");
    }
}
fn pts2(v: &[[f64; 2]]) -> (f64, f64, f64) {
    (v.len() as f64, v.iter().map(|p| p[0]).sum(), v.iter().map(|p| p[1]).sum())
}
fn jpts2(v: &Value) -> (f64, f64, f64) {
    let a = v.as_array().unwrap();
    (a.len() as f64, a.iter().map(|p| f(&p[0])).sum(), a.iter().map(|p| f(&p[1])).sum())
}
fn check_plan(p: &StudPlan, w: &Value, at: &str) {
    let pairs = [
        ("kind", p.kind),
        ("nx", p.nx),
        ("ny", p.ny),
        ("plates", p.plates),
        ("pitch", p.pitch),
        ("plateh", p.plateh),
        ("L", p.l),
        ("W", p.w),
        ("H", p.h),
        ("wall", p.wall),
        ("roof", p.roof),
        ("fit", p.fit),
        ("studR", p.stud_r),
        ("studH", p.stud_h),
        ("tubeR", p.tube_r),
        ("tubeRi", p.tube_ri),
        ("roofZ", p.roof_z),
        ("inset", p.inset),
    ];
    for (k, v) in pairs {
        assert!(close(v, f(&w[k])), "{at}: plan.{k}: {v} vs {}", w[k]);
    }
    for (name, got) in [("studs", &p.studs), ("tubes", &p.tubes)] {
        let (a, b, c) = (pts2(got), jpts2(&w[name]), ());
        let _ = c;
        assert!(a.0 == b.0 && close(a.1, b.1) && close(a.2, b.2), "{at}: {name}: {a:?} vs {b:?}");
    }
}
fn check_shape(s: &Shape, w: &Value, at: &str) {
    assert_eq!(s.pts.len() as f64, f(&w["np"]), "{at}: points");
    assert_eq!(s.faces.len() as f64, f(&w["nf"]), "{at}: faces");
    for i in 0..3 {
        let sum: f64 = s.pts.iter().map(|p| p[i]).sum();
        assert!(close(sum, f(&w["sum"][i])), "{at}: sum {i}: {sum} vs {}", w["sum"][i]);
    }
    let chk: usize = s.faces.iter().enumerate().map(|(k, fa)| fa.iter().map(|v| v * (k % 97 + 1)).sum::<usize>() + fa.len()).sum();
    assert_eq!(chk as f64, f(&w["chk"]), "{at}: face checksum");
    let faces_of = |v: &Value| -> Vec<Vec<usize>> {
        v.as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|x| f(x) as usize).collect()).collect()
    };
    let n = s.faces.len();
    assert_eq!(&s.faces[..3.min(n)], &faces_of(&w["fhead"])[..], "{at}: first faces");
    assert_eq!(&s.faces[n.saturating_sub(3)..], &faces_of(&w["ftail"])[..], "{at}: last faces");
    let pts_of = |v: &Value| -> Vec<[f64; 3]> { v.as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), f(&p[2])]).collect() };
    let near = |a: &[[f64; 3]], b: &[[f64; 3]], what: &str| {
        assert_eq!(a.len(), b.len(), "{at}: {what}");
        for (p, q) in a.iter().zip(b) {
            assert!((0..3).all(|i| close(p[i], q[i])), "{at}: {what}: {p:?} vs {q:?}");
        }
    };
    near(&s.pts[..3.min(s.pts.len())], &pts_of(&w["head"]), "first points");
    near(&s.pts[s.pts.len().saturating_sub(3)..], &pts_of(&w["tail"]), "last points");
    if w.get("pts").is_some() {
        near(&s.pts, &pts_of(&w["pts"]), "points");
        assert_eq!(s.faces, faces_of(&w["faces"]), "{at}: faces");
    }
}

#[test]
fn stud_meshes_and_plans_match_js() {
    let o = oracle();
    let cases = o["cases"].as_array().unwrap();
    assert!(cases.len() >= 40);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let sz = sizes_of(&c["sizes"]);
        let (plan, shape) = match c["fn"].as_str().unwrap() {
            "studBrick" => (stud_brick_plan(&sz), stud_brick(&sz)),
            "studHoles" => (piece_plan(&sz).plan, stud_holes(&sz)),
            "studUnder" => (piece_plan(&sz).plan, stud_under(&sz)),
            _ => (piece_plan(&sz).plan, studs_only(&sz)),
        };
        if c["fn"] != "studBrick" {
            let pp = piece_plan(&sz);
            assert!(
                close(pp.hole_r, f(&c["plan"]["holeR"]))
                    && close(pp.hole_h, f(&c["plan"]["holeH"]))
                    && close(pp.depth, f(&c["plan"]["depth"])),
                "{name}: piece plan"
            );
        }
        check_plan(&plan, &c["plan"], name);
        check_shape(&shape, &c["shape"], name);
    }
}

#[test]
fn stud_sizes_match_js() {
    let o = oracle();
    for c in o["clamp"].as_array().unwrap() {
        // a JSON null is the JS's NaN / Infinity; a string is read as Number(string) does for plain numbers
        let input: HashMap<String, f64> = c["in"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, x)| (k.clone(), if let Some(t) = x.as_str() { t.parse::<f64>().unwrap_or(f64::NAN) } else { f(x) }))
            .collect();
        let id = c["id"].as_str().unwrap();
        let got = stud_clamp_sizes(id, &input).unwrap();
        same_map(&got, &c["out"], &format!("clamp {id} {}", c["in"]));
    }
    for (id, want) in o["defaults"].as_object().unwrap() {
        same_map(&stud_default_sizes(id).unwrap(), want, id);
    }
    for c in o["whole"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let mut sizes = stud_default_sizes("studBrick").unwrap();
        for (k, v) in map_of(&c["sizes"]) {
            sizes.insert(k, v);
        }
        let fa: Vec<f64> = c["f"].as_array().unwrap().iter().map(f).collect();
        let got = stud_whole_scaled(id, &sizes, [fa[0], fa[1], fa[2]]).unwrap();
        same_map(&got, &c["out"], &format!("whole {id} {} {}", c["sizes"], c["f"]));
    }
    assert!(stud_clamp_sizes("box", &HashMap::new()).is_none());
}
