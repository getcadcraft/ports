//! site3d.js (0.17.0): `creaseNormals`, `surfaceNormals`, `surfaceMesh` (per-corner crease normals), `cutFillFor`, `cutFillForPair`
//! against the module run under Node, on TINs built by tin.js (real delaunator).
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs s3d_surf_oracle.mjs > tests/data/site3d_surface_oracle.json`
//! (the loader maps the bare imports `delaunator` and `robust-predicates` to their vendored copies). Meshes are Float32 in the
//! JavaScript: compared to 1e-5 (relative); normals (Float64) to 1e-9.
mod oracle_util;
use cc_civil::project::GradedResult;
use cc_civil::site3d::*;
use cc_civil::tin::Surface;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::sync::Arc;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/site3d_surface_oracle.json")).unwrap_or(Value::Null)
}
fn f64s(v: &Value) -> Vec<f64> {
    v.as_array().cloned().unwrap_or_default().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}
fn surface(d: &Value) -> Surface {
    let tris: Vec<u32> = f64s(&d["tris"]).iter().map(|v| *v as u32).collect();
    Surface::new(f64s(&d["x"]), f64s(&d["y"]), f64s(&d["z"]), tris, d["ox"].as_f64().unwrap_or(0.0), d["oy"].as_f64().unwrap_or(0.0))
}
fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-5 * (1.0 + a.abs().max(b.abs())), "{what}: {a} vs {b}");
}
fn same_array(js: &Value, rust: &[f64], what: &str) {
    if js.is_array() {
        let a = f64s(js);
        assert_eq!(a.len(), rust.len(), "{what} length");
        for (i, (x, y)) in a.iter().zip(rust).enumerate() {
            near(*x, *y, &format!("{what}[{i}]"));
        }
        return;
    }
    assert_eq!(js["n"].as_u64().unwrap_or(u64::MAX) as usize, rust.len(), "{what} count");
    near(js["sum"].as_f64().unwrap_or(f64::NAN), rust.iter().sum(), &format!("{what} sum"));
    for (i, v) in f64s(&js["first"]).iter().enumerate() {
        near(*v, rust[i], &format!("{what} first {i}"));
    }
    for (i, v) in f64s(&js["last"]).iter().rev().enumerate() {
        near(*v, rust[rust.len() - 1 - i], &format!("{what} last {i}"));
    }
}
fn f(v: &[f32]) -> Vec<f64> {
    v.iter().map(|x| f64::from(*x)).collect()
}
fn colour(d: f64) -> [f64; 3] {
    if d >= 1e9 { [0.5, 0.5, 0.5] } else { [(d / 5.0).clamp(0.0, 1.0), (-d / 5.0).clamp(0.0, 1.0), 0.2] }
}
fn graded(s: Surface) -> SurfRef {
    SurfRef::Graded(Arc::new(GradedResult {
        surface: Some(Arc::new(s)),
        notes: Vec::new(),
        errors: Vec::new(),
        report_items: Vec::new(),
        regions: Vec::new(),
        extra_regions: Vec::new(),
        items: Vec::new(),
    }))
}

#[test]
fn crease_and_smooth_normals_match_the_javascript() {
    let o = oracle();
    for n in o["normals"].as_array().cloned().unwrap_or_default() {
        let s = surface(&o["surfaces"][n["s"].as_str().unwrap_or("")]);
        let ex = n["exag"].as_f64().unwrap_or(1.0);
        let what = format!("{} x{ex}", n["s"]);
        assert_same(&n["crease"], &json!(crease_normals(&s, ex, CREASE_DEGREES)), &format!("{what} crease"));
        assert_same(&n["crease5"], &json!(crease_normals(&s, ex, 5.0)), &format!("{what} crease 5"));
        assert_same(&n["crease60"], &json!(crease_normals(&s, ex, 60.0)), &format!("{what} crease 60"));
        assert_same(&n["smooth"], &json!(surface_normals(&s, ex)), &format!("{what} smooth"));
    }
}

#[test]
fn the_surface_mesh_with_crease_normals_matches_the_javascript() {
    let o = oracle();
    for m in o["meshes"].as_array().cloned().unwrap_or_default() {
        let s = surface(&o["surfaces"][m["s"].as_str().unwrap_or("")]);
        let org = Origin {
            x: m["O"]["x"].as_f64().unwrap_or(0.0),
            y: m["O"]["y"].as_f64().unwrap_or(0.0),
            z: m["O"]["z"].as_f64().unwrap_or(0.0),
        };
        let bands = m["bands"].is_object().then(|| {
            let cols: Vec<[f64; 3]> =
                m["bands"]["colors"].as_array().cloned().unwrap_or_default().iter().map(|c| [f64s(c)[0], f64s(c)[1], f64s(c)[2]]).collect();
            (f64s(&m["bands"]["levels"]), cols)
        });
        let r = surface_mesh(&s, org, m["exag"].as_f64().unwrap_or(1.0), bands.as_ref(), [0.2, 0.4, 0.6]);
        let what = format!("{} x{} bands {}", m["s"], m["exag"], bands.is_some());
        same_array(&m["positions"], &f(&r.positions), &format!("{what} positions"));
        same_array(&m["normals"], &f(&r.normals), &format!("{what} normals"));
        same_array(&m["colors"], &f(&r.colors), &format!("{what} colors"));
        same_array(&m["indices"], &r.indices.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(), &format!("{what} indices"));
        if m["full"].is_object() {
            same_array(&m["full"]["positions"], &f(&r.positions), &format!("{what} full positions"));
            same_array(&m["full"]["normals"], &f(&r.normals), &format!("{what} full normals"));
            same_array(
                &m["full"]["indices"],
                &r.indices.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(),
                &format!("{what} full indices"),
            );
        }
    }
}

#[test]
fn cut_fill_for_and_for_pair_match_the_javascript() {
    let o = oracle();
    let mut input = SiteInput::empty("ft");
    input.eg = Some(graded(surface(&o["surfaces"]["eg"])));
    input.fg = Some(graded(surface(&o["surfaces"]["fg"])));
    let pad = surface(&o["surfaces"]["pad"]);
    let extra = |k: &str| if k == "sf3" { Some(&pad) } else { None };
    let cf: &dyn Fn(f64) -> [f64; 3] = &colour;
    let mut checked = 0;
    for c in o["cutfill"].as_array().cloned().unwrap_or_default() {
        let name = c["name"].as_str().unwrap_or("").to_string();
        let regions: Vec<Vec<(f64, f64)>> = c["spec"]["regions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|r| {
                r.as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|p| (p["x"].as_f64().unwrap_or(0.0), p["y"].as_f64().unwrap_or(0.0)))
                    .collect()
            })
            .collect();
        let spec = CutFillSpec {
            regions,
            color_at: Some(cf),
            base: c["spec"]["base"].as_str().unwrap_or("eg").to_string(),
            comp: c["spec"]["comp"].as_str().unwrap_or("fg").to_string(),
        };
        let exag = match &c["spec"]["exag"] {
            Value::Number(n) => n.as_f64().unwrap_or(1.0),
            _ if name == "for-x" => f64::NAN,
            _ => 1.0,
        };
        let r = if name.starts_with("pair-") {
            cut_fill_for_pair(&input, &extra, exag, Some(&spec))
        } else if name == "for-nospec" {
            cut_fill_for(&input, exag, None)
        } else if name == "for-nofg" {
            let mut i2 = SiteInput::empty("ft");
            i2.eg = input.eg.clone();
            cut_fill_for(&i2, exag, Some(&spec))
        } else {
            cut_fill_for(&input, exag, Some(&spec))
        };
        if c["ok"].as_bool() != Some(true) {
            assert!(r.is_none(), "{name}: refused in the JavaScript");
            continue;
        }
        let Some(r) = r else { panic!("{name}: refused") };
        checked += 1;
        assert_eq!(r.result.pieces as u64, c["pieces"].as_u64().unwrap_or(u64::MAX), "{name} pieces");
        near(c["cut"].as_f64().unwrap_or(f64::NAN), r.result.cut, &format!("{name} cut"));
        near(c["fill"].as_f64().unwrap_or(f64::NAN), r.result.fill, &format!("{name} fill"));
        let keys: Vec<&str> = r.meshes.iter().map(|(k, _)| k.as_str()).collect();
        let want: Vec<String> =
            c["keys"].as_array().cloned().unwrap_or_default().iter().map(|k| k.as_str().unwrap_or("").to_string()).collect();
        assert_eq!(keys, want.iter().map(String::as_str).collect::<Vec<_>>(), "{name} keys");
        for (k, m) in &r.meshes {
            let js = &c["meshes"][k];
            same_array(&js["positions"], &f(&m.positions), &format!("{name} {k} positions"));
            same_array(&js["normals"], &f(&m.normals), &format!("{name} {k} normals"));
            same_array(&js["colors"], &f(&m.colors), &format!("{name} {k} colors"));
            same_array(&js["depth"], &f(&m.depth), &format!("{name} {k} depth"));
            same_array(&js["indices"], &m.indices.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(), &format!("{name} {k} indices"));
        }
    }
    assert!(checked >= 8);
}
