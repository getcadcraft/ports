//! print-supports.js — the supports preview (0.7 LC.21): which faces overhang past a set angle, simple column or tree
//! supports from them down to the bed (or the model below) and about how much material they take. A preview, not a
//! slicer. Same order of floating-point operations as the JS; the rays are [`crate::print_geom::ray_nearest`].

use std::collections::HashMap;

use cc_m3d::js;

use crate::print_geom::{RayHit, TriMesh, ray_nearest, tri_mesh};
use crate::print3d::Mesh;

/// `supportPreview` options (the JS defaults in [`Default`]).
#[derive(Clone, Debug)]
pub struct SupportOpts {
    pub angle: f64,
    pub spacing: f64,
    /// "columns" or "tree" (anything else draws columns and says so)
    pub style: String,
    pub density: f64,
    pub tip: f64,
    pub branch: f64,
    pub bed_z: Option<f64>,
    pub max_points: f64,
}
impl Default for SupportOpts {
    fn default() -> Self {
        Self { angle: 45.0, spacing: 3.0, style: "columns".into(), density: 0.15, tip: 0.6, branch: 45.0, bed_z: None, max_points: 20000.0 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Supports {
    pub overhang: Vec<u32>,
    pub overhang_area: f64,
    pub points: usize,
    pub columns: f64,
    pub branches: f64,
    pub to_model: f64,
    pub segs: Vec<f64>,
    pub radii: Vec<f64>,
    pub volume: f64,
    pub bed_z: f64,
    pub style: &'static str,
    pub angle: f64,
    pub spacing: f64,
}

fn at(v: &[f64], k: usize) -> f64 {
    v.get(k).copied().unwrap_or(f64::NAN)
}
fn ix(t: &TriMesh, k: usize) -> usize {
    (t.i.get(k).copied().unwrap_or(0) as usize).saturating_mul(3)
}

/// `supportPreview(mesh, opts)`.
pub fn support_preview(mesh: &Mesh, o: &SupportOpts) -> Supports {
    let t = tri_mesh(mesh);
    support_preview_on(&t, o)
}

/// The same with the triangle mesh already built (the JS `T` option).
pub fn support_preview_on(t: &TriMesh, o: &SupportOpts) -> Supports {
    let (angle, spacing, density, tip, branch, max_points) = (o.angle, o.spacing, o.density, o.tip, o.branch, o.max_points);
    let tree = o.style == "tree";
    let nt = t.nt;
    let z_bed = o.bed_z.unwrap_or(if nt > 0 { t.lo[2] } else { 0.0 });
    let cos_limit = (90.0 - angle) * std::f64::consts::PI / 180.0;
    let cos_limit = crate::jsx::cos(cos_limit);
    let mx = js::max(js::max(js::max(t.size[0], t.size[1]), t.size[2]), 1.0);
    let z_tol = js::max(1e-3, 1e-6 * mx);
    let mut over: Vec<usize> = Vec::new();
    let mut overhang_area = 0.0;
    for tr in 0..nt {
        let nz = at(&t.n, tr * 3 + 2);
        if !(nz < -cos_limit) || at(&t.a, tr) == 0.0 || at(&t.a, tr).is_nan() {
            continue;
        }
        let (a, b, c) = (ix(t, tr * 3), ix(t, tr * 3 + 1), ix(t, tr * 3 + 2));
        if (at(&t.p, a + 2) - z_bed).abs() <= z_tol && (at(&t.p, b + 2) - z_bed).abs() <= z_tol && (at(&t.p, c + 2) - z_bed).abs() <= z_tol
        {
            continue;
        }
        over.push(tr);
        overhang_area += at(&t.a, tr);
    }
    let ox = 0.5 + 1.234567e-6;
    let oy = 0.5 + 2.345671e-6;
    let mut pts: Vec<f64> = Vec::new();
    let s = js::max(spacing, (overhang_area / max_points).sqrt());
    for &tr in &over {
        let (a, b, c) = (ix(t, tr * 3), ix(t, tr * 3 + 1), ix(t, tr * 3 + 2));
        let (ax, ay, bx, by, cx, cy) = (at(&t.p, a), at(&t.p, a + 1), at(&t.p, b), at(&t.p, b + 1), at(&t.p, c), at(&t.p, c + 1));
        let den = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy);
        if den.abs() < 1e-12 {
            continue;
        }
        let i0 = (js::min(js::min(ax, bx), cx) / s - ox).ceil();
        let i1 = (js::max(js::max(ax, bx), cx) / s - ox).floor();
        let j0 = (js::min(js::min(ay, by), cy) / s - oy).ceil();
        let j1 = (js::max(js::max(ay, by), cy) / s - oy).floor();
        if !(i0.is_finite() && i1.is_finite() && j0.is_finite() && j1.is_finite()) {
            continue;
        }
        let mut i = i0;
        while i <= i1 {
            let mut j = j0;
            while j <= j1 {
                let x = (i + ox) * s;
                let y = (j + oy) * s;
                let l1 = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / den;
                let l2 = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / den;
                let l3 = 1.0 - l1 - l2;
                if !(l1 < 0.0 || l2 < 0.0 || l3 < 0.0) {
                    pts.extend_from_slice(&[x, y, l1 * at(&t.p, a + 2) + l2 * at(&t.p, b + 2) + l3 * at(&t.p, c + 2)]);
                }
                j += 1.0;
            }
            i += 1.0;
        }
    }
    let np = pts.len() / 3;
    let mut bottom = vec![0f64; np];
    let mut on_model = vec![false; np];
    let mut hit = RayHit::default();
    let eps = js::max(1e-4, z_tol);
    for k in 0..np {
        let (x, y, z) = (pts[k * 3], pts[k * 3 + 1], pts[k * 3 + 2]);
        let d = ray_nearest(t, [x, y, z - eps], [0.0, 0.0, -1.0], 0.0, js::max(0.0, z - eps - z_bed), None, Some(&mut hit));
        if d >= 0.0 {
            bottom[k] = z - eps - d;
            on_model[k] = true;
        } else {
            bottom[k] = z_bed;
        }
    }
    let mut r = Supports {
        overhang: over.iter().map(|x| *x as u32).collect(),
        overhang_area,
        points: np,
        bed_z: z_bed,
        style: if tree { "tree" } else { "columns" },
        angle,
        spacing: s,
        ..Default::default()
    };
    let pi = std::f64::consts::PI;
    let mut column = |r: &mut Supports, k: usize| {
        let h = pts[k * 3 + 2] - bottom[k];
        if h <= eps {
            return;
        }
        r.segs.extend_from_slice(&[pts[k * 3], pts[k * 3 + 1], pts[k * 3 + 2], pts[k * 3], pts[k * 3 + 1], bottom[k]]);
        r.radii.push(if tree { tip } else { s * (density / pi).sqrt() });
        r.volume += if tree { pi * tip * tip * h } else { s * s * density * h };
        r.columns += 1.0;
        if on_model[k] {
            r.to_model += 1.0;
        }
    };
    if !tree {
        for k in 0..np {
            column(&mut r, k);
        }
    } else {
        let cell = 4.0 * s;
        let mut order: Vec<String> = Vec::new();
        let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
        for k in 0..np {
            if pts[k * 3 + 2] - bottom[k] <= eps {
                continue;
            }
            let key = format!("{},{}", js::num_str((pts[k * 3] / cell).floor()), js::num_str((pts[k * 3 + 1] / cell).floor()));
            match groups.get_mut(&key) {
                Some(g) => g.push(k),
                None => {
                    order.push(key.clone());
                    groups.insert(key, vec![k]);
                }
            }
        }
        let tan_b = crate::jsx::tan(branch * pi / 180.0);
        for key in &order {
            let Some(g) = groups.get(key) else { continue };
            if g.len() < 2 {
                column(&mut r, g[0]);
                continue;
            }
            let (mut mx, mut my) = (0.0, 0.0);
            for &k in g {
                mx += pts[k * 3];
                my += pts[k * 3 + 1];
            }
            mx /= g.len() as f64;
            my /= g.len() as f64;
            let mut jz = f64::INFINITY;
            for &k in g {
                jz = js::min(jz, pts[k * 3 + 2] - js::hypot(&[pts[k * 3] - mx, pts[k * 3 + 1] - my]) / tan_b);
            }
            let dj = ray_nearest(t, [mx, my, jz], [0.0, 0.0, -1.0], 0.0, js::max(0.0, jz - z_bed), None, Some(&mut hit));
            let trunk_inside = dj >= 0.0 && hit.back;
            let jb = if dj >= 0.0 { jz - dj } else { z_bed };
            let mut joined: Vec<usize> = Vec::new();
            for &k in g {
                let (px, py, pz) = (pts[k * 3], pts[k * 3 + 1], pts[k * 3 + 2]);
                if trunk_inside || jz <= bottom[k] + eps || jz <= z_bed + eps {
                    column(&mut r, k);
                    continue;
                }
                let (dx, dy, dz) = (mx - px, my - py, jz - (pz - eps));
                let l = js::hypot(&[dx, dy, dz]);
                if l > eps && ray_nearest(t, [px, py, pz - eps], [dx / l, dy / l, dz / l], 0.0, l, None, None) >= 0.0 {
                    column(&mut r, k);
                    continue;
                }
                joined.push(k);
            }
            if joined.len() < 2 {
                for &k in &joined {
                    column(&mut r, k);
                }
                continue;
            }
            for &k in &joined {
                let (px, py, pz) = (pts[k * 3], pts[k * 3 + 1], pts[k * 3 + 2]);
                r.segs.extend_from_slice(&[px, py, pz, mx, my, jz]);
                r.radii.push(tip);
                r.volume += pi * tip * tip * js::hypot(&[mx - px, my - py, jz - pz]);
                r.branches += 1.0;
            }
            let rr = tip * (joined.len() as f64).sqrt();
            r.segs.extend_from_slice(&[mx, my, jz, mx, my, jb]);
            r.radii.push(rr);
            r.volume += pi * rr * rr * (jz - jb);
            r.columns += 1.0;
            if dj >= 0.0 {
                r.to_model += 1.0;
            }
        }
    }
    r
}
