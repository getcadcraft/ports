//! cutFillMeshes of cutfill-3d.js (0.17.0) against the module run under Node, on surfaces built by tin.js (real delaunator).
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs cf_mesh_oracle.mjs > tests/data/cutfill_3d_mesh_oracle.json`
//! (the loader maps the bare imports `delaunator` and `robust-predicates` to their vendored copies). Meshes are Float32 in the
//! JavaScript: compared to 1e-5 (relative); the whole arrays for the first case, count / sum / first / last for the others.
use cc_civil::cutfill_3d::*;
use cc_civil::tin::Surface;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/cutfill_3d_mesh_oracle.json")).unwrap_or(Value::Null)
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
fn colour(d: f64) -> [f64; 3] {
    if d >= 1e9 { [0.5, 0.5, 0.5] } else { [(d / 5.0).clamp(0.0, 1.0), (-d / 5.0).clamp(0.0, 1.0), 0.2] }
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
    let first = f64s(&js["first"]);
    let last = f64s(&js["last"]);
    for (i, v) in first.iter().enumerate() {
        near(*v, rust[i], &format!("{what} first {i}"));
    }
    for (i, v) in last.iter().rev().enumerate() {
        near(*v, rust[rust.len() - 1 - i], &format!("{what} last {i}"));
    }
}
fn same_mesh(js: &Value, m: &CutFillMesh, what: &str) {
    let f = |v: &[f32]| v.iter().map(|x| f64::from(*x)).collect::<Vec<f64>>();
    same_array(&js["positions"], &f(&m.positions), &format!("{what} positions"));
    same_array(&js["normals"], &f(&m.normals), &format!("{what} normals"));
    same_array(&js["colors"], &f(&m.colors), &format!("{what} colors"));
    same_array(&js["depth"], &f(&m.depth), &format!("{what} depth"));
    same_array(&js["indices"], &m.indices.iter().map(|v| f64::from(*v)).collect::<Vec<_>>(), &format!("{what} indices"));
}

#[test]
fn the_exact_cut_and_fill_meshes_match_the_javascript() {
    let o = oracle();
    let surf = |k: &str| surface(&o["surfaces"][k]);
    let (eg, fg, big, far) = (surf("eg"), surf("fg"), surf("fgBig"), surf("far"));
    let mut ok_cases = 0;
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let name = c["name"].as_str().unwrap_or("").to_string();
        let regions: Vec<Vec<(f64, f64)>> = c["regions"]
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
        let exag = c["exag"].as_f64().unwrap_or(1.0);
        let org =
            (c["origin"]["x"].as_f64().unwrap_or(0.0), c["origin"]["y"].as_f64().unwrap_or(0.0), c["origin"]["z"].as_f64().unwrap_or(0.0));
        let (ne, nf) = (f64s(&c["normals"]["eg"]), f64s(&c["normals"]["fg"]));
        let has_n = c["normals"].is_object();
        let cf: &dyn Fn(f64) -> [f64; 3] = &colour;
        let opts = CutFillOpts {
            origin: org,
            exag,
            regions: &regions,
            normals_eg: has_n.then_some(ne.as_slice()),
            normals_fg: has_n.then_some(nf.as_slice()),
            color_at: if c["nocolor"].as_bool() == Some(true) { None } else { Some(cf) },
        };
        let second = match name.as_str() {
            "bigger-fg" => Some(&big),
            "far-apart" => Some(&far),
            "no-surface" => None,
            _ => Some(&fg),
        };
        let r = cut_fill_meshes(Some(&eg), second, &opts);
        if c["ok"].as_bool() != Some(true) {
            let why = r.as_ref().err().map(CutFillWhy::word);
            assert_eq!(why, c["why"].as_str(), "{name}: why");
            continue;
        }
        let Ok(r) = r else { panic!("{name}: refused: {:?}", r.err()) };
        ok_cases += 1;
        assert_eq!(r.pieces as u64, c["pieces"].as_u64().unwrap_or(u64::MAX), "{name}: pieces");
        assert_eq!(r.triangles as u64, c["triangles"].as_u64().unwrap_or(u64::MAX), "{name}: triangles");
        near(c["cut"].as_f64().unwrap_or(f64::NAN), r.cut, &format!("{name}: cut"));
        near(c["fill"].as_f64().unwrap_or(f64::NAN), r.fill, &format!("{name}: fill"));
        same_mesh(&c["eg"], &r.eg, &format!("{name} eg"));
        same_mesh(&c["fg"], &r.fg, &format!("{name} fg"));
    }
    assert!(ok_cases >= 6, "the oracle holds the working cases");
}
