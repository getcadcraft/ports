//! `Manifold::decompose` and `Manifold::warp` against manifold-3d 3.5.4's wasm: `tests/decompose_warp_oracle.mjs` writes
//! `tests/decompose_warp.json`. The solids are built here the way the oracle builds them (not from the mesh it hands out,
//! which would round the positions to single precision): a piece taken out of a solid keeps the double-precision
//! positions (shown by moving it by a translation), keeps the order of its faces and vertices; a warped solid comes out
//! with its vertices and faces sorted again. Positions and triangle indices are compared exactly.

use cc_manifold::Manifold;
use serde_json::Value;

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}

fn same(m: &Manifold, want: &Value) -> Option<String> {
    let g = m.get_mesh();
    let (wv, wt) = (nums(&want["vp"]), nums(&want["tv"]));
    let gv: Vec<f64> = g.vert_properties.iter().map(|x| f64::from(*x)).collect();
    let gt: Vec<f64> = g.tri_verts.iter().map(|x| f64::from(*x)).collect();
    if gv != wv {
        let i = (0..gv.len().min(wv.len())).find(|&i| gv[i] != wv[i]);
        return Some(format!("positions ({} vs {} floats), first difference {:?}", gv.len(), wv.len(), i.map(|i| (gv[i], wv[i]))));
    }
    if gt != wt {
        return Some(format!("triangles ({} vs {} indices)", gt.len(), wt.len()));
    }
    None
}

fn solid(name: &str) -> Manifold {
    let x = 54.523_893_421_169_305;
    let cube = |a: f64, b: f64, c: f64| Manifold::cube([a, b, c], false);
    let cut = |dx: f64, dy: f64| cube(100.0, 50.0, 2.0).subtract(&cube(60.0, 60.0, 10.0).translate([x - 60.0 + dx, -5.0 + dy, -4.0]));
    match name {
        "cut_plane" => cut(0.0, 0.0),
        "cut_plane2" => cut(0.3, 0.1),
        "three" => cube(4.0, 4.0, 4.0)
            .add(&cube(4.0, 4.0, 4.0).translate([10.123_456_789_012, 0.0, 0.0]))
            .add(&cube(2.0, 2.0, 2.0).translate([0.0, 20.333_333_333_3, 0.777_777_777_7])),
        "frame" => cube(10.0, 10.0, 3.0)
            .subtract(&cube(6.0, 6.0, 5.0).translate([2.000_000_1, 2.0, -1.0]))
            .add(&cube(1.0, 1.0, 1.0).translate([4.333_333_333_3, 4.777_777_777_7, 0.5])),
        _ => cube(3.0, 3.0, 3.0).translate([0.123_456_789, 0.5, 0.25]),
    }
}

#[test]
fn decompose_keeps_what_the_whole_had_like_the_wasm() {
    let oracle: Value = serde_json::from_str(include_str!("decompose_warp.json")).expect("oracle json");
    let mut bad = Vec::new();
    for c in oracle["decompose"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        let shift = nums(&c["shift"]);
        let pieces = solid(name).decompose();
        let want = c["pieces"].as_array().expect("pieces");
        if pieces.len() != want.len() {
            bad.push(format!("{name}: {} pieces != {}", pieces.len(), want.len()));
            continue;
        }
        for (i, (p, w)) in pieces.iter().zip(want).enumerate() {
            if let Some(why) = same(p, &w["plain"]) {
                bad.push(format!("{name} piece {i}: {why}"));
            }
            let moved = p.translate([shift[0], shift[1], shift[2]]);
            if let Some(why) = same(&moved, &w["moved"]) {
                bad.push(format!("{name} piece {i} moved: {why}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn warp_sorts_the_solid_again_like_the_wasm() {
    let oracle: Value = serde_json::from_str(include_str!("decompose_warp.json")).expect("oracle json");
    let mut bad = Vec::new();
    for c in oracle["warp"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        let m = match name {
            "cut" => solid("cut_plane2").refine_to_length(5.0),
            "frame" => solid("frame"),
            "cube" => Manifold::cube([2.0, 3.0, 4.0], false),
            _ => Manifold::cube([2.0, 3.0, 4.0], false).rotate(10.0, 20.0, 30.0).translate([1.0, 1.0, 1.0]),
        };
        // (the oracle's function changes x in place, then uses the new x for z)
        let r = m.warp(&|p| {
            let x = p[0] + 0.01 * p[0] * p[2];
            [x, p[1] * 1.1, p[2] + 0.02 * x * x]
        });
        if let Some(why) = same(&r, &c["want"]) {
            bad.push(format!("{name}: {why}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
