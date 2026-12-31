//! `bentPrims` of drawings.js (0.17.0): a bent plate (bend.js) in a general-arrangement view. Seen along its bend lines it is one outline of its true side;
//! seen any other way each leg and each bend is outlined on its own. The mark is written along the leg that shows longest.

use crate::bend::{formed, side_loop};
use crate::build::Part;
use crate::drawings::hull;
use crate::geom::{V3, dot, to_world};

/// The view a part is drawn in: the axes of its sheet (right, up, toward the viewer).
#[derive(Clone, Copy, Debug)]
pub struct BentView {
    pub r: V3,
    pub u: V3,
    pub n: V3,
}

/// One outline of a bent plate: the points in view millimetres, how near and how far it lies along the view's depth, the mark it carries, and the line
/// the mark is written along (only on the first).
#[derive(Clone, Debug, PartialEq)]
pub struct BentPrim {
    pub pts: Vec<[f64; 2]>,
    pub depth: [f64; 2],
    pub tag: String,
    pub along: Option<[[f64; 2]; 2]>,
}

fn depth_of(over: &[V3], n: V3) -> [f64; 2] {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for p in over {
        let d = dot(*p, n);
        lo = lo.min(d);
        hi = hi.max(d);
    }
    [lo, hi]
}

/// `bentPrims(part, view, P, tag)`; empty when the part has no bends.
pub fn bent_prims(part: &Part, view: &BentView, tag: &str) -> Vec<BentPrim> {
    let Some(b) = part.shaped.bends.as_ref() else { return Vec::new() };
    let lay = &b.layout;
    let (t2, w) = (part.profile.t() / 2.0, part.profile.width / 2.0);
    let pj = |p: V3| [dot(p, view.r), dot(p, view.u)];
    let at = |u: f64, v: f64, x: f64| {
        let [vv, xx] = formed(lay, v, x);
        to_world(&part.frame, xx, u, vv, part.voff)
    };
    let mut cuts = vec![0.0];
    for q in &lay.bends {
        cuts.push(q.s0);
        cuts.push(q.s1);
    }
    cuts.push(part.length);
    let mut pieces: Vec<Vec<V3>> = Vec::new();
    for (i, w2) in cuts.windows(2).enumerate() {
        let (a, z) = (w2.first().copied().unwrap_or(0.0), w2.get(1).copied().unwrap_or(0.0));
        let n = if i % 2 == 1 { 8_u32 } else { 1 }; // leg, bend, leg ...
        let mut pts = Vec::new();
        for k in 0..=n {
            for [u, v] in [[-w, -t2], [w, -t2], [w, t2], [-w, t2]] {
                pts.push(at(u, v, a + (z - a) * f64::from(k) / f64::from(n)));
            }
        }
        pieces.push(pts);
    }
    let mut out: Vec<BentPrim> = if dot(part.frame.u, view.n).abs() > 0.98 {
        let over: Vec<V3> = pieces.iter().flatten().copied().collect();
        let pts = side_loop(lay, part.profile.t(), part.length)
            .into_iter()
            .map(|[x, v]| pj(to_world(&part.frame, x, 0.0, v, part.voff)))
            .collect();
        vec![BentPrim { pts, depth: depth_of(&over, view.n), tag: String::new(), along: None }]
    } else {
        pieces
            .iter()
            .map(|pts| BentPrim {
                pts: hull(&pts.iter().map(|p| pj(*p)).collect::<Vec<_>>()),
                depth: depth_of(pts, view.n),
                tag: String::new(),
                along: None,
            })
            .collect()
    };
    // the mark is written along the leg that shows longest
    let mut along = None;
    let mut best = 0.0;
    for pair in cuts.chunks(2) {
        let (Some(&c0), Some(&c1)) = (pair.first(), pair.get(1)) else { continue };
        let (a, z) = (pj(at(0.0, 0.0, c0)), pj(at(0.0, 0.0, c1)));
        let l = (z[0] - a[0]).hypot(z[1] - a[1]);
        if l > best {
            best = l;
            along = Some([a, z]);
        }
    }
    if let Some(first) = out.first_mut() {
        first.tag = tag.to_string();
        first.along = along;
    }
    out
}
