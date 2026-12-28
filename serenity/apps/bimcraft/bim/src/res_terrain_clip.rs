//! res-terrain.js (MW.1535), a ground surface cut to a boundary ring: `clipSurface` and `keepFaces`, over the TIN of cc-civil
//! (the JavaScript 0.17.0 `app/res-terrain.js`, with `tin.js`).

use cc_civil::geo::{P2, P3};
use cc_civil::tin::{Breakline, Surface, ZPt, build_surface, surface_from_faces};
use serde_json::{Value as J, json};

use crate::res_terrain_pure::ground_edges_in;

/// What `keepFaces` returns: the surface itself (every triangle passes), a new surface, or nothing.
#[derive(Debug, Clone)]
pub enum Kept {
    /// Every triangle passed: the JavaScript returns the very surface it was given.
    All,
    Part(Surface),
}

/// geom2d `pointInRing`.
fn in_poly(x: f64, y: f64, p: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let mut j = p.len().wrapping_sub(1);
    for (i, a) in p.iter().enumerate() {
        let Some(b) = p.get(j) else { break };
        if (a[1] > y) != (b[1] > y) && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `keepFaces(surface, ok)`: the surface's triangles whose middle passes `ok`; `None` when none does.
pub fn keep_faces(surface: &Surface, ok: &dyn Fn(f64, f64) -> bool) -> Option<Kept> {
    let (pts, faces) = surface.to_faces();
    let at = |i: u32| pts.get(i as usize).copied().unwrap_or(P3 { x: f64::NAN, y: f64::NAN, z: f64::NAN });
    let keep: Vec<&[u32; 3]> = faces
        .iter()
        .filter(|f| {
            let (a, b, c) = (at(f[0]), at(f[1]), at(f[2]));
            ok((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0)
        })
        .collect();
    if keep.len() == faces.len() {
        return Some(Kept::All);
    }
    if keep.is_empty() {
        return None;
    }
    let mut seen: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut used: Vec<Option<P3>> = vec![];
    let mut out: Vec<Vec<f64>> = vec![];
    for f in keep {
        let mut row = vec![];
        for &i in f {
            let k = *seen.entry(i).or_insert_with(|| {
                used.push(Some(at(i)));
                used.len() - 1
            });
            row.push(k as f64);
        }
        out.push(row);
    }
    surface_from_faces(&used, &out).surface.map(Kept::Part)
}

/// `clipSurface(surface, ring)`: a surface cut to a boundary ring `[[x, y]...]` (any shape that does not cross itself). The ground's
/// triangle edges and the ring's edges are both kept, so the heights inside are exactly those of `surface`. `None` when nothing of the
/// ground is inside.
pub fn clip_surface(surface: &Surface, ring: &[[f64; 2]]) -> Option<Kept> {
    let (pts, faces) = surface.to_faces();
    let n = ring.len();
    let mut points: Vec<ZPt> = pts.iter().filter(|p| in_poly(p.x, p.y, ring)).map(|p| ZPt { x: p.x, y: p.y, z: Some(p.z) }).collect();
    let ground = json!({
        "pts": pts.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect::<Vec<J>>(),
        "faces": faces.iter().map(|f| json!([f[0], f[1], f[2]])).collect::<Vec<J>>(),
    });
    let jp = |p: &J| P3 {
        x: p["x"].as_f64().unwrap_or(f64::NAN),
        y: p["y"].as_f64().unwrap_or(f64::NAN),
        z: p["z"].as_f64().unwrap_or(f64::NAN),
    };
    let mut lines: Vec<Breakline> = ground_edges_in(&ground, ring, None)
        .as_array()
        .map(|a| {
            a.iter()
                .map(|l| Breakline {
                    pts: l["pts"].as_array().map(|p| p.iter().map(jp).collect()).unwrap_or_default(),
                    ..Breakline::default()
                })
                .collect()
        })
        .unwrap_or_default();
    let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; n];
    for e in 0..n {
        let (p, q) = (ring[e], ring[(e + 1) % n]);
        let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
        let l2 = {
            let v = ex * ex + ey * ey;
            if v == 0.0 { 1.0 } else { v }
        };
        for v in &pts {
            let t = ((v.x - p[0]) * ex + (v.y - p[1]) * ey) / l2;
            if t > 0.0 && t < 1.0 && ((v.x - p[0]) * ey - (v.y - p[1]) * ex).abs() / l2.sqrt() < 1.0 {
                cuts[e].push(t);
            }
        }
        let mut seen: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
        for f in &faces {
            for k in 0..3 {
                let (i, j) = (f[k], f[(k + 1) % 3]);
                let key = if i < j { (i, j) } else { (j, i) };
                if !seen.insert(key) {
                    continue;
                }
                let (Some(a), Some(b)) = (pts.get(i as usize), pts.get(j as usize)) else { continue };
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let den = ex * dy - ey * dx;
                if den.abs() < 1e-9 {
                    continue;
                }
                let t = ((a.x - p[0]) * dy - (a.y - p[1]) * dx) / den;
                let u = ((a.x - p[0]) * ey - (a.y - p[1]) * ex) / den;
                if t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&u) {
                    cuts[e].push(t);
                }
            }
        }
        cuts[e].sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let at = |t: f64| {
            let (x, y) = (p[0] + ex * t, p[1] + ey * t);
            surface.elevation_at(x, y, 1e-6).map(|z| P3 { x, y, z })
        };
        for c in 0..cuts[e].len().saturating_sub(1) {
            if (cuts[e][c + 1] - cuts[e][c]) * l2.sqrt() < 1.0 {
                continue;
            }
            if let (Some(a), Some(b)) = (at(cuts[e][c]), at(cuts[e][c + 1])) {
                lines.push(Breakline { pts: vec![a, b], ..Breakline::default() });
            }
        }
    }
    for [x, y] in ring {
        if let Some(z) = surface.elevation_at(*x, *y, 1e-6) {
            points.push(ZPt { x: *x, y: *y, z: Some(z) });
        }
    }
    if points.len() + lines.len() * 2 < 3 {
        return None;
    }
    let boundary: Option<&[P2]> = None;
    let built = build_surface(&points, &lines, boundary, 0.0);
    let s = built.surface?;
    let kept = keep_faces(&s, &|x, y| in_poly(x, y, ring) && surface.elevation_at(x, y, 1e-9).is_some());
    kept.map(|k| match k {
        Kept::All => Kept::Part(s),
        part => part,
    })
}
