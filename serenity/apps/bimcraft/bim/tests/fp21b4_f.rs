// Oracle test for res_terrain_brush. The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_f_oracle.json by:
//   node tests/fp21b4_f_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use std::collections::HashSet;

use cc_bim::jsv::{jnum, num};
use cc_bim::res_terrain_brush as b;
use cc_bim::res_terrain_shape::{Face, Pt};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_f_oracle.json");

fn pt(v: &J) -> Pt {
    Pt { x: num(v.get("x")), y: num(v.get("y")), z: num(v.get("z")) }
}
fn pj(p: &Pt) -> J {
    json!({ "x": jnum(p.x), "y": jnum(p.y), "z": jnum(p.z) })
}
fn faces(v: &J) -> Vec<Face> {
    v.as_array()
        .map(|a| a.iter().map(|f| [num(f.get(0)) as usize, num(f.get(1)) as usize, num(f.get(2)) as usize]).collect())
        .unwrap_or_default()
}
fn fj(f: &[Face]) -> J {
    J::Array(f.iter().map(|x| json!([x[0], x[1], x[2]])).collect())
}
fn xy(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|p| [num(p.get("x")), num(p.get("y"))]).collect()).unwrap_or_default()
}
fn nums(v: &J) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| num(Some(x))).collect()).unwrap_or_default()
}
fn stroke_json(r: &[(usize, f64)]) -> J {
    J::Array(r.iter().map(|(i, z)| json!({ "i": i, "z": jnum(*z) })).collect())
}
fn opt_or(o: &J, k: &str, d: f64) -> f64 {
    o.get(k).map_or(d, |v| num(Some(v)))
}
fn stroke(cache: &mut b::GridCache, pts: &[Pt], tri: &[Face], o: &J) -> Vec<(usize, f64)> {
    let set: HashSet<usize> = o["fixed"]["set"].as_array().map(|a| a.iter().map(|x| num(Some(x)) as usize).collect()).unwrap_or_default();
    let above = o["fixed"].get("zAbove").map(|v| num(Some(v)));
    let zf = move |_i: usize, p: &Pt| above.is_some_and(|a| p.z > a);
    let fixed = if o["fixed"].get("set").is_some() {
        b::Fixed::Set(&set)
    } else if above.is_some() {
        b::Fixed::Fn(&zf)
    } else {
        b::Fixed::None
    };
    let target = match o.get("target") {
        Some(J::Array(a)) => Some(b::Target::List(a.iter().map(|x| num(Some(x))).collect())),
        Some(J::Number(n)) => Some(b::Target::Height(n.as_f64().unwrap_or(f64::NAN))),
        Some(_) => Some(b::Target::Height(f64::NAN)),
        None => None,
    };
    let opts = b::BrushOpts {
        mode: o["mode"].as_str().unwrap_or("raise").to_string(),
        at: xy(&o["at"]),
        r: opt_or(o, "r", 0.0),
        amount: opt_or(o, "amount", 0.0),
        falloff: opt_or(o, "falloff", 1.0),
        target,
        boundary: o.get("boundary").and_then(J::as_array).map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()),
        fixed,
    };
    b::brush_stroke(cache, pts, tri, &opts)
}

fn run_with(meshes: &[J], f: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    let mesh = |i: usize| -> (Vec<Pt>, Vec<Face>) {
        let m = &meshes[num(a.get(i)) as usize];
        (m["pts"].as_array().map(|p| p.iter().map(pt).collect()).unwrap_or_default(), faces(&m["faces"]))
    };
    Some(match f {
        "brushWeight" => jnum(b::brush_weight(num(a.first()), num(a.get(1)), num(a.get(2)))),
        "brushStroke" => {
            let (pts, fc) = mesh(0);
            stroke_json(&stroke(&mut b::GridCache::new(), &pts, &fc, &arg(1)))
        }
        "dabsAlong" => {
            let path = xy(&arg(0));
            J::Array(b::dabs_along(&path, num(a.get(1))).iter().map(|p| json!({ "x": jnum(p[0]), "y": jnum(p[1]) })).collect())
        }
        "densify" => {
            let (pts, fc) = mesh(0);
            let d = arg(1);
            let r = b::densify(
                &pts,
                &fc,
                &xy(&d["at"]),
                num(d.get("r")),
                num(d.get("spacing")),
                d.get("limit").map_or(f64::INFINITY, |v| num(Some(v))),
            );
            json!({ "points": r.points.iter().map(pj).collect::<Vec<_>>(), "faces": fj(&r.faces), "added": r.added, "capped": r.capped })
        }
        "liveStroke" => {
            let (mut pts, fc) = mesh(0);
            let mut cache = b::GridCache::new();
            let first = stroke(&mut cache, &pts, &fc, &arg(1));
            let d = arg(2);
            let (nf, added, capped) = b::densify_in_place(
                &mut cache,
                &mut pts,
                &fc,
                &xy(&d["at"]),
                num(d.get("r")),
                num(d.get("spacing")),
                d.get("limit").map_or(f64::INFINITY, |v| num(Some(v))),
            );
            let second = stroke(&mut cache, &pts, &nf, &arg(3));
            json!({ "a": stroke_json(&first), "b": stroke_json(&second), "added": added, "capped": capped, "n": pts.len(), "faces": fj(&nf) })
        }
        "strokeCutFill" => {
            let (pts, fc) = mesh(0);
            let ch: Option<HashSet<usize>> = arg(2).as_array().map(|a| a.iter().map(|x| num(Some(x)) as usize).collect());
            let (cut, fill) = b::stroke_cut_fill(&pts, &nums(&arg(1)), &fc, ch.as_ref());
            json!({ "cut": jnum(cut), "fill": jnum(fill) })
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let doc: J = serde_json::from_str(DOC).unwrap_or(J::Null);
    let meshes: Vec<J> = doc["meshes"].as_array().cloned().unwrap_or_default();
    let bad = fp19f_common::check(DOC, &|f, a| run_with(&meshes, f, a));
    assert!(
        bad.is_empty(),
        "{} of the cases differ:\n{}",
        bad.len(),
        bad.iter().take(10).map(|s| s.chars().take(500).collect::<String>()).collect::<Vec<_>>().join("\n")
    );
}
