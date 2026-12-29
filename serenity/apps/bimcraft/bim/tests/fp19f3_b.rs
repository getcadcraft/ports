// Oracle test for res_terrain_clip (clipSurface, keepFaces of res-terrain.js) and `Surface::aspect_of` (tin.js 0.17.0): the expected values come
// from the JavaScript (node tests/fp19f3_b_oracle.mjs tests/data/fp19f3_b_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::res_terrain_clip::{Kept, clip_surface, keep_faces};
use cc_civil::geo::P2;
use cc_civil::tin::{Surface, ZPt, build_surface};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f3_b_oracle.json");

fn build(points: &J) -> Surface {
    let pts: Vec<ZPt> = points
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| ZPt { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN), z: p["z"].as_f64() })
                .collect()
        })
        .unwrap_or_default();
    let none: Option<&[P2]> = None;
    build_surface(&pts, &[], none, 0.0).surface.expect("the oracle's points make a surface")
}
// The oracle's canonical list: each triangle from its lowest vertex, the list sorted by the numbers rounded to 1e-5.
fn canon(s: &Surface) -> J {
    let (pts, faces) = s.to_faces();
    let mut tr: Vec<Vec<f64>> = faces
        .iter()
        .map(|f| {
            let v: Vec<_> = f.iter().map(|i| pts[*i as usize]).collect();
            let mut k = 0;
            for i in 1..3 {
                if v[i].x < v[k].x || (v[i].x == v[k].x && v[i].y < v[k].y) {
                    k = i;
                }
            }
            (0..3)
                .flat_map(|m| {
                    let p = v[(k + m) % 3];
                    [p.x, p.y, p.z]
                })
                .collect()
        })
        .collect();
    let area2 = |t: &Vec<f64>| ((t[3] - t[0]) * (t[7] - t[1]) - (t[6] - t[0]) * (t[4] - t[1])).abs();
    let all = tr.clone();
    tr.retain(|t| area2(t) >= 2.0);
    tr.sort_by(|a, b| {
        for i in 0..9 {
            let d = (a[i] * 1e5).round() - (b[i] * 1e5).round();
            if d != 0.0 {
                return d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
            }
        }
        std::cmp::Ordering::Equal
    });
    let mut verts: Vec<[f64; 3]> = pts.iter().map(|p| [p.x, p.y, p.z]).collect();
    verts.sort_by(|a, b| {
        for i in 0..3 {
            let d = (a[i] * 1e6).round() - (b[i] * 1e6).round();
            if d != 0.0 {
                return d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
            }
        }
        std::cmp::Ordering::Equal
    });
    let area: f64 = all.iter().map(|t| area2(t) / 2.0).sum();
    json!({ "points": pts.len(), "area": area, "verts": verts, "tris": tr })
}
fn pred(name: &str) -> Box<dyn Fn(f64, f64) -> bool> {
    match name {
        "half" => Box::new(|x, _| x < 3000.0),
        "none" => Box::new(|_, _| false),
        "all" => Box::new(|_, _| true),
        "diag" => Box::new(|x, y| x + y < 5000.0),
        "strip" => Box::new(|_, y| y > 1500.0 && y < 2600.0),
        _ => Box::new(|x, _| (x / 500.0).floor() % 2.0 == 0.0),
    }
}
fn kept_json(s: &Surface, r: Option<Kept>) -> J {
    match r {
        None => J::Null,
        Some(Kept::All) => canon(s),
        Some(Kept::Part(p)) => canon(&p),
    }
}

#[test]
fn fp19f3_b_clip_surface_keep_faces_aspect() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad = vec![];
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let a = c["args"].as_array().cloned().unwrap_or_default();
        let name = a[0].as_str().unwrap_or("");
        let got = match f {
            "clipSurface" => {
                let s = build(&doc["surfaces"][name]);
                let ring: Vec<[f64; 2]> =
                    a[2].as_array().expect("ring").iter().map(|p| [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)]).collect();
                kept_json(&s, clip_surface(&s, &ring))
            }
            "keepFaces" => {
                let s = build(&doc["surfaces"][name]);
                match keep_faces(&s, &*pred(a[1].as_str().unwrap_or(""))) {
                    Some(Kept::All) => json!({ "same": true, "surface": null }),
                    None => json!({ "same": false, "surface": null }),
                    Some(Kept::Part(p)) => json!({ "same": false, "surface": canon(&p) }),
                }
            }
            "build" => canon(&build(&doc["surfaces"][name])),
            "aspectOf" => {
                let s = if name == "flatplane" { build(&doc["flat"]) } else { build(&doc["surfaces"][name]) };
                let n = s.n_t;
                let rows: Vec<J> = (0..n)
                    .map(|t| {
                        if name == "flatplane" {
                            json!([s.aspect_of(t, 0.0), s.aspect_of(t, 5.0)])
                        } else {
                            json!([s.aspect_of(t, 0.0), s.aspect_of(t, 5.0), s.aspect_of(t, 50.0)])
                        }
                    })
                    .collect();
                let mut rows = rows;
                rows.sort_by(|a, b| {
                    for (x, y) in a.as_array().into_iter().flatten().zip(b.as_array().into_iter().flatten()) {
                        let d = (x.as_f64().unwrap_or(0.0) * 1e6).round() - (y.as_f64().unwrap_or(0.0) * 1e6).round();
                        if d != 0.0 {
                            return d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
                        }
                    }
                    std::cmp::Ordering::Equal
                });
                J::Array(rows)
            }
            _ => continue,
        };
        ran += 1;
        let (mut want, mut got) = (c["out"].clone(), got);
        if c["loose"] == true {
            want["tris"] = J::Null;
            got["tris"] = J::Null;
        }
        if let Err(e) = fp19f_common::same(&want, &got, &format!("{f}#{i}")) {
            bad.push(format!("{e} ({name})"));
        }
    }
    assert!(ran > 40);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
