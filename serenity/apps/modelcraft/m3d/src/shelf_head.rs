//! shapes-shelf-head.js (0.16 MW.998) — the Head form of the Shapes shelf: a smooth, faceless head on a short neck,
//! a stack of level superellipse rings joined by triangles. Metres, Z up, the face side -y. Sizes are the clamped
//! sizes of shapes-shelf.js by their JS names: width, depth, height, brow, jaw, neck, neckw, flat.

use crate::jsmath::JsMath;
use crate::shelf_deck::{Sizes, Surface, g};

const POINTS: usize = 48;
const EXPONENT: f64 = 2.3;
const CRANIUM: usize = 24;
const JAW: usize = 14;
const BLEND: usize = 8;
const CHIN_DEPTH: f64 = 0.8;
const FORWARD: f64 = 0.08;
const LEAST: f64 = 0.001;

fn power(v: f64) -> f64 {
    let sign = if v.is_nan() {
        f64::NAN
    } else if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        v
    };
    sign * v.abs().jpow(2.0 / EXPONENT)
}
fn unit() -> Vec<[f64; 2]> {
    (0..POINTS)
        .map(|i| {
            let a = (2.0 * core::f64::consts::PI * (i as f64)) / (POINTS as f64);
            [power(a.jcos()), power(a.jsin())]
        })
        .collect()
}
fn ease(u: f64) -> f64 {
    (1.0 - (core::f64::consts::PI * u).jcos()) / 2.0
}

/// `headPlan` / `levels`: the neck, the flat top and the two heights (and `round` for `headPlan`).
#[derive(Clone, Debug, PartialEq)]
pub struct Levels {
    pub neck: f64,
    pub flat: f64,
    pub brow_z: f64,
    pub total: f64,
}

pub fn levels(p: &Sizes) -> Levels {
    let neck = if g(p, "neck") < LEAST { 0.0 } else { g(p, "neck") };
    let mut flat = g(p, "flat").min(g(p, "brow") - 0.02);
    if flat < LEAST {
        flat = 0.0;
    }
    let brow_z = neck + g(p, "height") * (1.0 - g(p, "brow"));
    Levels { neck, flat, brow_z, total: neck + g(p, "height") * (1.0 - flat) }
}

#[derive(Clone, Copy, Debug)]
struct Ring {
    z: f64,
    a: f64,
    b: f64,
    s: f64,
}

fn rings(p: &Sizes) -> (Vec<Ring>, Option<f64>) {
    let lv = levels(p);
    let (neck, flat, brow_z, total) = (lv.neck, lv.flat, lv.brow_z, lv.total);
    let (a_, b_) = (g(p, "width") / 2.0, g(p, "depth") / 2.0);
    let chin = brow_z - neck;
    let above = neck + g(p, "height") - brow_z;
    let forward = |s: f64, b: f64| s.min(b_ - b);
    let depth = g(p, "depth");
    let jaw_ring = |i: usize| -> Ring {
        let e = ease(i as f64 / JAW as f64);
        let b = b_ - b_ * (1.0 - CHIN_DEPTH) * e;
        Ring { z: brow_z - chin * (i as f64 / JAW as f64), a: a_ - a_ * (1.0 - g(p, "jaw")) * e, b, s: forward(FORWARD * depth * e, b) }
    };
    let mut list: Vec<Ring> = Vec::new();
    if neck > 0.0 {
        let na = a_ * g(p, "neckw");
        let nb = b_ * g(p, "neckw");
        let blend = neck.min(g(p, "height") * 0.15);
        let at = jaw_ring(JAW);
        let into = |i: usize| -> Ring {
            let u = i as f64 / BLEND as f64;
            let e = ease(u);
            let b = at.b + (nb - at.b) * e;
            Ring { z: neck - blend * u, a: at.a + (na - at.a) * e, b, s: forward(FORWARD * depth, b) }
        };
        if neck - blend > LEAST / 10.0 {
            list.push(Ring { z: 0.0, ..into(BLEND) });
        }
        for i in (1..=BLEND).rev() {
            list.push(into(i));
        }
        list[0].z = 0.0;
        list.push(Ring { z: neck, ..at });
    } else {
        list.push(Ring { z: 0.0, ..jaw_ring(JAW) });
    }
    for i in (1..JAW).rev() {
        list.push(jaw_ring(i));
    }
    let top = if flat != 0.0 { ((total - brow_z) / above).jasin() } else { core::f64::consts::PI / 2.0 };
    let last = if flat != 0.0 { CRANIUM } else { CRANIUM - 1 };
    for i in 0..=last {
        let f = top * (i as f64 / CRANIUM as f64);
        let k = f.jcos();
        list.push(Ring { z: if flat != 0.0 && i == CRANIUM { total } else { brow_z + above * f.jsin() }, a: a_ * k, b: b_ * k, s: 0.0 });
    }
    (list, if flat != 0.0 { None } else { Some(total) })
}

/// The 48 points of one ring (`ringPoints`): `a`, `b`, `s`, `z` as in the ring.
pub fn ring_points(a: f64, b: f64, s: f64, z: f64) -> Vec<[f64; 3]> {
    unit().iter().map(|[c, sn]| [a * c, b * sn - s, z]).collect()
}

/// `headPlan` result.
#[derive(Clone, Debug, PartialEq)]
pub struct HeadPlan {
    pub neck: f64,
    pub flat: f64,
    pub brow_z: f64,
    pub total: f64,
    pub round: f64,
}

pub fn head_plan(p: &Sizes) -> HeadPlan {
    let l = levels(p);
    let brow = ring_points(g(p, "width") / 2.0, g(p, "depth") / 2.0, 0.0, l.brow_z);
    let mut round = 0.0;
    for (i, q) in brow.iter().enumerate() {
        let w = brow[(i + 1) % POINTS];
        round += (w[0] - q[0]).hypot(w[1] - q[1]);
    }
    HeadPlan { neck: l.neck, flat: l.flat, brow_z: l.brow_z, total: l.total, round }
}

pub fn head_solid(p: &Sizes) -> Surface {
    let (list, crown) = rings(p);
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for r in &list {
        pts.extend(ring_points(r.a, r.b, r.s, r.z));
    }
    let n = list.len();
    let at = |ring: usize, i: usize| ring * POINTS + (i % POINTS);
    let mut faces: Vec<Vec<usize>> = vec![(0..POINTS).map(|i| POINTS - 1 - i).collect()];
    for r in 0..n.saturating_sub(1) {
        for i in 0..POINTS {
            let (a, b, c, d) = (at(r, i), at(r, i + 1), at(r + 1, i + 1), at(r + 1, i));
            if (4 * i / POINTS) % 2 == 0 {
                faces.push(vec![a, b, c]);
                faces.push(vec![a, c, d]);
            } else {
                faces.push(vec![a, b, d]);
                faces.push(vec![b, c, d]);
            }
        }
    }
    match crown {
        None => faces.push((0..POINTS).map(|i| at(n - 1, i)).collect()),
        Some(c) => {
            let apex = pts.len();
            pts.push([0.0, 0.0, c]);
            for i in 0..POINTS {
                faces.push(vec![at(n - 1, i), at(n - 1, i + 1), apex]);
            }
        }
    }
    Surface { pts, faces }
}
