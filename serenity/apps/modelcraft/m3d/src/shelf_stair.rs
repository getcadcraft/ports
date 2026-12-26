//! shapes-shelf.js (0.15 MW.682; 0.16 MW.906–MW.998; 0.16 MW.997) — what the 0.16 file adds to the Shapes shelf's
//! recipes and the Rust `shapeshelf` (0.14) does not have: the entry stair (a flight up to a raised door, solid or
//! open, with handrails), the many-sided die (`trapezohedron`), and the size lists of the grated deck, the brick arch,
//! the brick capping and the head form, with `clampSizes` and the plan functions that read them
//! (`entryStairPlan`, `gratedDeckPlan`, `gratedDeckThin`, `brickArchPlan`, `brickCapPlan`, `headFormPlan`).
//!
//! A size list is `(k, def, min, max, int)`; `clamp_new` forces every size into its limits exactly as `clampSizes`
//! does (a missing or non-number size takes the default).

use std::collections::HashMap;

use crate::jsmath::JsMath;
use crate::shapeshelf::{circle, extrude, extrude_xz};
use crate::shelf_brick::{self, ArchPlan, CapPlan};
use crate::shelf_deck::{self, DeckPlan, Sizes, Surface, g};
use crate::shelf_head::{self, HeadPlan};

pub const STAIR_STYLES: [&str; 2] = ["solid", "open"];
pub const STAIR_RAILS: [&str; 4] = ["none", "left", "right", "both"];
const STAIR_MAX_STEPS: f64 = 200.0;
const TAU: f64 = core::f64::consts::PI * 2.0;

/// One size of a recipe.
pub type Spec = (&'static str, f64, f64, f64, bool);

/// The size list of one of the recipes this module covers (`shapeSizes`), or `None`.
pub fn new_sizes(id: &str) -> Option<Vec<Spec>> {
    Some(match id {
        "entryStair" => vec![
            ("height", 0.6, 0.02, 20.0, false),
            ("width", 1.2, 0.3, 20.0, false),
            ("deck", 1.2, 0.2, 20.0, false),
            ("rise", 0.175, 0.05, 0.5, false),
            ("steps", 0.0, 0.0, STAIR_MAX_STEPS, true),
            ("tread", 0.28, 0.1, 1.0, false),
            ("style", 0.0, 0.0, 1.0, true),
            ("rails", 3.0, 0.0, 3.0, true),
            ("handrail", 0.9, 0.3, 1.5, false),
            ("raildia", 0.05, 0.02, 0.2, false),
        ],
        "trapezohedron" => vec![
            ("sides", 5.0, 3.0, 24.0, true),
            ("width", 1.0, 0.001, 1000.0, false),
            ("depth", 1.0, 0.001, 1000.0, false),
            ("height", 1.0, 0.001, 1000.0, false),
        ],
        "gratedDeck" => vec![
            ("length", 2.0, 0.05, 100.0, false),
            ("width", 1.0, 0.05, 100.0, false),
            ("thickness", 0.03, 0.001, 1.0, false),
            ("frame", 0.05, 0.001, 1.0, false),
            ("bar", 0.008, 0.0001, 1.0, false),
            ("gap", 0.03, 0.0001, 1.0, false),
            ("bars", 0.0, 0.0, 1.0, true),
            ("deckstyle", 0.0, 0.0, 1.0, true),
            ("railfront", 1.0, 0.0, 1.0, true),
            ("railback", 0.0, 0.0, 1.0, true),
            ("railleft", 1.0, 0.0, 1.0, true),
            ("railright", 1.0, 0.0, 1.0, true),
            ("railh", 1.0, 0.02, 3.0, false),
            ("spacing", 1.0, 0.05, 10.0, false),
            ("railsize", 0.04, 0.0001, 0.5, false),
            ("toefront", 1.0, 0.0, 1.0, true),
            ("toeback", 0.0, 0.0, 1.0, true),
            ("toeleft", 1.0, 0.0, 1.0, true),
            ("toeright", 1.0, 0.0, 1.0, true),
            ("toeh", 0.1, 0.001, 0.5, false),
            ("ladder", 1.0, 0.0, 4.0, true),
            ("ladderw", 0.6, 0.02, 20.0, false),
            ("minprint", 0.0008, 0.00001, 0.1, false),
        ],
        "brickArch" => vec![
            ("span", 1.0, 0.05, 20.0, false),
            ("rise", 1.0, 0.2, 1.0, false),
            ("rings", 2.0, 1.0, 3.0, true),
            ("brickl", 0.215, 0.02, 1.0, false),
            ("brickt", 0.065, 0.005, 0.5, false),
            ("depth", 0.1025, 0.005, 5.0, false),
            ("joint", 0.01, 0.001, 0.1, false),
            ("rake", 0.004, 0.0005, 0.05, false),
            ("legs", 0.0, 0.0, 20.0, false),
            ("piece", 0.0, 0.0, 1.0, true),
        ],
        "brickCap" => vec![
            ("length", 2.0, 0.05, 100.0, false),
            ("wall", 0.215, 0.02, 2.0, false),
            ("brickl", 0.215, 0.05, 1.0, false),
            ("brickw", 0.1025, 0.02, 0.5, false),
            ("brickh", 0.065, 0.02, 0.5, false),
            ("joint", 0.01, 0.001, 0.1, false),
            ("rake", 0.004, 0.0005, 0.05, false),
            ("courses", 2.0, 0.0, 6.0, true),
            ("edge", 1.0, 0.0, 1.0, true),
            ("bond", 0.5, 0.0, 0.5, false),
        ],
        "headForm" => vec![
            ("width", 0.155, 0.05, 2.0, false),
            ("depth", 0.195, 0.05, 2.0, false),
            ("height", 0.23, 0.05, 2.0, false),
            ("brow", 0.38, 0.2, 0.6, false),
            ("jaw", 0.6, 0.3, 1.0, false),
            ("neck", 0.06, 0.0, 0.5, false),
            ("neckw", 0.7, 0.3, 0.95, false),
            ("flat", 0.0, 0.0, 0.3, false),
        ],
        _ => return None,
    })
}

/// `clampSizes(id, sizes)` for these recipes: every size forced into its limits.
pub fn clamp_new(id: &str, sizes: &HashMap<String, f64>) -> Option<Sizes> {
    let mut out = Sizes::new();
    for (k, def, min, max, int) in new_sizes(id)? {
        let mut v = sizes.get(k).copied().unwrap_or(f64::NAN);
        if !v.is_finite() {
            v = def;
        }
        if int {
            v = crate::js::round(v);
        }
        out.insert(k.to_string(), v.max(min).min(max));
    }
    Some(out)
}

/// `gratedDeckPlan(sizes)`.
pub fn grated_deck_plan(sizes: &HashMap<String, f64>) -> Option<DeckPlan> {
    Some(shelf_deck::deck_plan(&clamp_new("gratedDeck", sizes)?))
}
/// `gratedDeckThin(sizes)`.
pub fn grated_deck_thin(sizes: &HashMap<String, f64>) -> Option<Vec<(&'static str, f64)>> {
    Some(shelf_deck::deck_thin(&clamp_new("gratedDeck", sizes)?))
}
/// `brickArchPlan(sizes)`.
pub fn brick_arch_plan(sizes: &HashMap<String, f64>) -> Option<ArchPlan> {
    Some(shelf_brick::arch_plan(&clamp_new("brickArch", sizes)?))
}
/// `brickCapPlan(sizes)` of shapes-shelf.js.
pub fn brick_cap_plan(sizes: &HashMap<String, f64>) -> Option<CapPlan> {
    Some(shelf_brick::brick_cap_plan(&clamp_new("brickCap", sizes)?))
}
/// `headFormPlan(sizes)`.
pub fn head_form_plan(sizes: &HashMap<String, f64>) -> Option<HeadPlan> {
    Some(shelf_head::head_plan(&clamp_new("headForm", sizes)?))
}

/// What `stairPlan` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct StairPlan {
    pub steps: f64,
    pub treads: f64,
    pub rise: f64,
    pub run: f64,
    pub length: f64,
}

/// `stairPlan(p)`: the steps an entry stair of these (clamped) sizes has.
pub fn stair_plan(p: &Sizes) -> StairPlan {
    let steps =
        if g(p, "steps") > 0.0 { g(p, "steps") } else { STAIR_MAX_STEPS.min(1f64.max((g(p, "height") / g(p, "rise") - 1e-9).ceil())) };
    let treads = steps - 1.0;
    let rise = g(p, "height") / steps;
    let run = treads * g(p, "tread");
    StairPlan { steps, treads, rise, run, length: run + g(p, "deck") }
}

/// `entryStairPlan(sizes)`.
pub fn entry_stair_plan(sizes: &HashMap<String, f64>) -> Option<StairPlan> {
    Some(stair_plan(&clamp_new("entryStair", sizes)?))
}

/// `deckCentre(p)`.
pub fn deck_centre(p: &Sizes) -> f64 {
    stair_plan(p).length / 2.0 - g(p, "deck") / 2.0
}

fn joined(parts: Vec<Surface>) -> Surface {
    let mut out = Surface::default();
    for s in parts {
        let at = out.pts.len();
        out.pts.extend(s.pts.iter().copied());
        out.faces.extend(s.faces.iter().map(|f| f.iter().map(|i| i + at).collect()));
    }
    out
}
fn moved(s: &Surface, dx: f64, dy: f64, dz: f64) -> Surface {
    Surface { pts: s.pts.iter().map(|q| [q[0] + dx, q[1] + dy, q[2] + dz]).collect(), faces: s.faces.clone() }
}
fn to_surface(s: crate::shapeshelf::Shape) -> Surface {
    Surface { pts: s.pts, faces: s.faces }
}
fn block(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Surface {
    moved(&to_surface(extrude(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]], z1 - z0)), 0.0, 0.0, z0)
}
fn slab(lp: &[[f64; 2]], y0: f64, y1: f64) -> Surface {
    let mut kept: Vec<[f64; 2]> = Vec::new();
    for (i, q) in lp.iter().enumerate() {
        if i == 0 || (q[0] - lp[i - 1][0]).hypot(q[1] - lp[i - 1][1]) > 1e-12 {
            kept.push(*q);
        }
    }
    moved(&to_surface(extrude_xz(&kept, y1 - y0)), 0.0, (y0 + y1) / 2.0, 0.0)
}

/// The solid stair as one closed shell: a column under each tread and one under the landing, `w` half the width
/// (`stairSolid`).
pub fn stair_solid(xs: &[f64], hs: &[f64], w: f64) -> Surface {
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut seen: HashMap<[u64; 3], usize> = HashMap::new();
    let mut v = |x: f64, y: f64, z: f64, pts: &mut Vec<[f64; 3]>| -> usize {
        let k = [x.to_bits(), y.to_bits(), z.to_bits()];
        // the JS keys on the numbers' text, so 0 and -0 are one key
        let k = [if x == 0.0 { 0 } else { k[0] }, if y == 0.0 { 0 } else { k[1] }, if z == 0.0 { 0 } else { k[2] }];
        *seen.entry(k).or_insert_with(|| {
            pts.push([x, y, z]);
            pts.len() - 1
        })
    };
    let n = hs.len();
    for i in 0..n {
        let (a, b, h) = (xs[i], xs[i + 1], hs[i]);
        let low = if i > 0 { hs[i - 1] } else { 0.0 };
        let mut sides = |lp: &[[f64; 2]], pts: &mut Vec<[f64; 3]>, faces: &mut Vec<Vec<usize>>| {
            faces.push(lp.iter().map(|q| v(q[0], -w, q[1], pts)).collect());
            let mut f: Vec<usize> = lp.iter().map(|q| v(q[0], w, q[1], pts)).collect();
            f.reverse();
            faces.push(f);
        };
        if i > 0 {
            sides(&[[a, 0.0], [b, 0.0], [b, h], [a, low]], &mut pts, &mut faces);
            sides(&[[a, low], [b, h], [a, h]], &mut pts, &mut faces);
        } else {
            sides(&[[a, 0.0], [b, 0.0], [b, h], [a, h]], &mut pts, &mut faces);
        }
        let mut across = |x0: f64, z0: f64, x1: f64, z1: f64, pts: &mut Vec<[f64; 3]>, faces: &mut Vec<Vec<usize>>| {
            faces.push(vec![v(x0, -w, z0, pts), v(x1, -w, z1, pts), v(x1, w, z1, pts), v(x0, w, z0, pts)]);
        };
        across(b, 0.0, a, 0.0, &mut pts, &mut faces);
        across(a, h, b, h, &mut pts, &mut faces);
        across(a, low, a, h, &mut pts, &mut faces);
    }
    if n > 0 {
        let x = xs[n];
        let q = vec![v(x, -w, hs[n - 1], &mut pts), v(x, -w, 0.0, &mut pts), v(x, w, 0.0, &mut pts), v(x, w, hs[n - 1], &mut pts)];
        faces.push(q);
    }
    Surface { pts, faces }
}

/// A round bar of radius `r` along the points `[[x, z]]` in the plane at `y`, mitred at the bends, both ends closed
/// (`bar`; `n` is 12 in the JS).
pub fn bar(path: &[[f64; 2]], y: f64, r: f64, n: usize) -> Surface {
    let dirs: Vec<[f64; 2]> = path
        .windows(2)
        .map(|w| {
            let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            let l = dx.hypot(dz);
            [dx / l, dz / l]
        })
        .collect();
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for (k, q) in path.iter().enumerate() {
        let a = dirs[k.saturating_sub(1).min(dirs.len().saturating_sub(1))];
        let b = dirs[k.min(dirs.len().saturating_sub(1))];
        let (na, nb) = ([-a[1], a[0]], [-b[1], b[0]]);
        let d = 1.0 + na[0] * nb[0] + na[1] * nb[1];
        let m = [(na[0] + nb[0]) / d, (na[1] + nb[1]) / d];
        for j in 0..n {
            let t = (TAU * j as f64) / n as f64;
            pts.push([q[0] + r * t.jcos() * m[0], y + r * t.jsin(), q[1] + r * t.jcos() * m[1]]);
        }
    }
    let last = (path.len() - 1) * n;
    let mut faces: Vec<Vec<usize>> = vec![(0..n).collect(), (0..n).map(|j| last + n - 1 - j).collect()];
    for k in 0..path.len() - 1 {
        for j in 0..n {
            let i = (j + 1) % n;
            let (a, b) = (k * n, k * n + n);
            faces.push(vec![a + j, b + j, b + i, a + i]);
        }
    }
    Surface { pts, faces }
}

/// `entryStair(p)`: the entry stair as one solid (or a few closed shells that run into each other).
pub fn entry_stair(p: &Sizes) -> Surface {
    let sp = stair_plan(p);
    let (t, r, run, l) = (sp.treads, sp.rise, sp.run, sp.length);
    let (gt, h, w) = (g(p, "tread"), g(p, "height"), g(p, "width") / 2.0);
    let s = r / gt;
    let open = g(p, "style") == 1.0;
    let sw = 0.05f64.min(g(p, "width") * 0.1);
    let lip = 0.02f64.min(r * 0.15);
    let mut parts: Vec<Surface> = Vec::new();
    let nt = t as usize;
    if !open {
        let mut xs: Vec<f64> = (0..=nt).map(|i| i as f64 * gt).collect();
        xs.push(l);
        let mut hs: Vec<f64> = (0..nt).map(|i| (i as f64 + 1.0) * r).collect();
        hs.push(h);
        parts.push(stair_solid(&xs, &hs, w));
    } else {
        let thick = 0.04f64.min(r * 0.5);
        let deep = r + thick + lip + 0.03;
        let under = h + lip - deep;
        let mut side: Vec<[f64; 2]> = vec![[0.0, 0.0], [0.0, if t != 0.0 { r + lip } else { h + lip }], [run, h + lip], [l, h + lip]];
        if under > 1e-9 {
            side.push([l, under]);
            side.push([run, under]);
            side.push([(deep - r - lip) / s, 0.0]);
        } else {
            side.push([l, 0.0]);
        }
        parts.push(slab(&side, w - sw, w));
        parts.push(slab(&side, -w, -w + sw));
        let e = sw * 0.1;
        let in_ = w - sw / 2.0;
        for i in 1..=nt {
            let fi = i as f64;
            parts.push(block((fi - 1.0) * gt + e, fi * gt + e, -in_, in_, fi * r - thick, fi * r));
        }
        parts.push(block(run + e, l - e, -in_, in_, h - thick, h));
        if under > 1e-9 {
            let leg = sw * 0.8;
            let x1 = l - sw * 0.15;
            for y in [w - sw / 2.0, -w + sw / 2.0] {
                parts.push(block(x1 - leg, x1, y - leg / 2.0, y + leg / 2.0, 0.0, under + deep / 2.0));
            }
        }
    }
    let rails = g(p, "rails");
    if rails != 0.0 {
        let dia = g(p, "raildia").min(g(p, "width") / 4.0);
        let pr = dia * 0.4;
        let hr = g(p, "handrail");
        let a = dia.max(0.06).min(g(p, "deck") / 4.0);
        let first = if t != 0.0 { a.min(gt / 2.0) } else { a };
        let axis = |x: f64| (if x < run { s * x + r } else { h }) + hr;
        let foot = |x: f64| -> f64 {
            let top = if x < run {
                if open { s * x + r + lip } else { ((x / gt).floor() + 1.0) * r }
            } else if open {
                h + lip
            } else {
                h
            };
            top - 0.03f64.min(r / 2.0)
        };
        let marks: Vec<f64> = if t != 0.0 { vec![first, run + a, l - a] } else { vec![first, l - a] };
        let mut at = vec![marks[0]];
        for k in 1..marks.len() {
            let from = marks[k - 1];
            let gap = marks[k] - from;
            let n = 1f64.max((gap / 1.2).ceil());
            let mut i = 1.0;
            while i <= n {
                at.push(from + (gap * i) / n);
                i += 1.0;
            }
        }
        let mut path: Vec<[f64; 2]> = vec![[first - pr * 1.6, axis(first - pr * 1.6)]];
        if t != 0.0 {
            path.push([run, h + hr]);
        }
        path.push([l - a + pr * 1.6, h + hr]);
        let yc = w - sw.max(dia) / 2.0;
        let mut sides: Vec<f64> = Vec::new();
        if rails == 1.0 || rails == 3.0 {
            sides.push(yc);
        }
        if rails == 2.0 || rails == 3.0 {
            sides.push(-yc);
        }
        for y in sides {
            parts.push(bar(&path, y, dia / 2.0, 12));
            for x in &at {
                let z = foot(*x);
                let c: Vec<[f64; 2]> = circle(pr, 12, 0.0).iter().map(|q| [q[0] + x, q[1] + y]).collect();
                parts.push(moved(&to_surface(extrude(&c, axis(*x) - z)), 0.0, 0.0, z));
            }
        }
    }
    moved(&joined(parts), -l / 2.0, 0.0, 0.0)
}

/// `trapezohedron({sides, width, depth, height})`: kite faces around two points on the axis.
pub fn trapezohedron(p: &Sizes) -> Surface {
    let (n, width, depth, height) = (g(p, "sides"), g(p, "width"), g(p, "depth"), g(p, "height"));
    let nn = n as usize;
    let c = (core::f64::consts::PI / n).jcos();
    let mid = height / 2.0;
    let h = mid * ((1.0 - c) / (1.0 + c));
    let phase = if n % 2.0 != 0.0 { core::f64::consts::PI / 4.0 } else { 0.0 };
    let up = circle(1.0, nn, phase);
    let low = circle(1.0, nn, phase + core::f64::consts::PI / n);
    let all: Vec<[f64; 2]> = up.iter().chain(low.iter()).copied().collect();
    let mx_of = |k: usize| all.iter().fold(f64::NEG_INFINITY, |a, q| a.max(q[k]));
    let mn_of = |k: usize| all.iter().fold(f64::INFINITY, |a, q| a.min(q[k]));
    let span = |k: usize| mx_of(k) - mn_of(k);
    let mean = |k: usize| (mx_of(k) + mn_of(k)) / 2.0;
    let (sx, sy, mx, my) = (width / span(0), depth / span(1), mean(0), mean(1));
    let ring = |lp: &[[f64; 2]], z: f64| -> Vec<[f64; 3]> { lp.iter().map(|q| [(q[0] - mx) * sx, (q[1] - my) * sy, z]).collect() };
    let mut pts: Vec<[f64; 3]> = vec![[-mx * sx, -my * sy, 0.0], [-mx * sx, -my * sy, height]];
    pts.extend(ring(&up, mid + h));
    pts.extend(ring(&low, mid - h));
    let mut faces = Vec::new();
    for i in 0..nn {
        let u = |i: usize| 2 + (i % nn);
        let d = |i: usize| 2 + nn + (i % nn);
        faces.push(vec![1, u(i), d(i), u(i + 1)]);
        faces.push(vec![0, d(i + 1), u(i + 1), d(i)]);
    }
    Surface { pts, faces }
}
