//! shapes-shelf-deck.js (0.15 MW.865) — the grated deck of the Shapes shelf: a deck of bars in a frame (or the same
//! bars raised on a solid plate), with railings, toe plates and a ladder opening, every part a box along the axes,
//! the boxes joined into one closed solid (`unionBoxes`: the space cut into cells at every box face, the surface
//! being the faces between a filled and an empty cell).
//!
//! Sizes `p` are the clamped sizes of shapes-shelf.js, by their JS names: length, width, thickness, frame, bar, gap,
//! bars (0 along the length, 1 across), deckstyle, rail{front,back,left,right}, railh, spacing, railsize,
//! toe{front,back,left,right}, toeh, ladder (0 none, 1 front, 2 back, 3 left, 4 right), ladderw, minprint. Front
//! is the edge at -y, back +y, left -x, right +x.

use std::collections::HashMap;

/// The sizes of a recipe by name (an unset size reads as 0, where the JS would read `undefined`).
pub type Sizes = HashMap<String, f64>;

/// A box `[x0, x1, y0, y1, z0, z1]`.
pub type Box6 = [f64; 6];

/// A closed surface of polygons: points and faces (index lists).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub pts: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
}

pub const DECK_MAX_BARS: f64 = 400.0;
const MAX_POSTS: f64 = 100.0;
const SNAP: f64 = 1e-6;
pub const DECK_EDGES: [&str; 4] = ["front", "back", "left", "right"];

pub(crate) fn g(p: &Sizes, k: &str) -> f64 {
    p.get(k).copied().unwrap_or(0.0)
}

/// `deckPlan` result.
#[derive(Clone, Debug, PartialEq)]
pub struct DeckPlan {
    pub bars: f64,
    pub gap: f64,
    pub capped: bool,
    pub frame: f64,
    pub span: f64,
}

pub fn deck_plan(p: &Sizes) -> DeckPlan {
    let frame = g(p, "frame").min(0.45 * g(p, "length").min(g(p, "width")));
    let span = (if g(p, "bars") != 0.0 { g(p, "length") } else { g(p, "width") }) - 2.0 * frame;
    let fit = ((span - g(p, "gap")) / (g(p, "bar") + g(p, "gap")) + 1e-9).floor().max(0.0);
    let bars = DECK_MAX_BARS.min(fit);
    DeckPlan { bars, gap: (span - bars * g(p, "bar")) / (bars + 1.0), capped: fit > DECK_MAX_BARS, frame, span }
}

/// The runs of an edge `len` long: the whole edge, or the two sides of the ladder opening.
fn runs(p: &Sizes, edge: &str, len: f64, post: f64) -> Vec<[f64; 2]> {
    let idx = DECK_EDGES.iter().position(|e| *e == edge).map_or(-1.0, |i| (i + 1) as f64);
    if g(p, "ladder") != idx {
        return vec![[0.0, len]];
    }
    let clear = g(p, "ladderw").min(len - 2.0 * post);
    if clear > 0.0 { vec![[0.0, (len - clear) / 2.0], [(len + clear) / 2.0, len]] } else { vec![[0.0, len]] }
}

pub fn deck_boxes(p: &Sizes) -> Vec<Box6> {
    let (l, w, t) = (g(p, "length"), g(p, "width"), g(p, "thickness"));
    let mut out: Vec<Box6> = Vec::new();
    let plan = deck_plan(p);
    let (bars, gap, f) = (plan.bars, plan.gap, plan.frame);
    out.push([0.0, l, 0.0, f, 0.0, t]);
    out.push([0.0, l, w - f, w, 0.0, t]);
    out.push([0.0, f, f, w - f, 0.0, t]);
    out.push([l - f, l, f, w - f, 0.0, t]);
    if g(p, "deckstyle") != 0.0 {
        out.push([0.0, l, 0.0, w, 0.0, t / 2.0]);
    }
    let bar = g(p, "bar");
    let nb = bars as usize;
    for i in 0..nb {
        let a = f + gap + (i as f64) * (bar + gap);
        out.push(if g(p, "bars") != 0.0 { [a, a + bar, f, w - f, 0.0, t] } else { [f, l - f, a, a + bar, 0.0, t] });
    }
    for edge in DECK_EDGES {
        let rail = g(p, &format!("rail{edge}")) != 0.0;
        let toe = g(p, &format!("toe{edge}")) != 0.0;
        if !rail && !toe {
            continue;
        }
        let along_x = edge == "front" || edge == "back";
        let len = if along_x { l } else { w };
        let deep = if along_x { w } else { l };
        let put = |u0: f64, u1: f64, v: f64, z0: f64, z1: f64, out: &mut Vec<Box6>| {
            let (v0, v1) = if edge == "back" || edge == "right" { (deep - v, deep) } else { (0.0, v) };
            out.push(if along_x { [u0, u1, v0, v1, z0, z1] } else { [v0, v1, u0, u1, z0, z1] });
        };
        let s = g(p, "railsize").min(len / 3.0).min(deep / 3.0);
        let (railh, toeh, spacing) = (g(p, "railh"), g(p, "toeh"), g(p, "spacing"));
        for [a, b] in runs(p, edge, len, s) {
            if toe {
                put(a, b, bar.min(deep / 4.0), t, t + toeh, &mut out);
            }
            if !rail {
                continue;
            }
            let (first, last) = (a + s / 2.0, b - s / 2.0);
            let travel = (last - first).max(0.0);
            let n = if travel > SNAP { MAX_POSTS.min((travel / spacing - 1e-9).ceil()) } else { 0.0 };
            let nn = if n.is_nan() { 0 } else { n as usize };
            for i in 0..=nn {
                let c = if n != 0.0 { first + (travel * (i as f64)) / n } else { first };
                put(c - s / 2.0, c + s / 2.0, s, t, t + railh, &mut out);
            }
            put(a, b, s, t + (railh - s).max(0.0), t + railh, &mut out);
            if railh > 2.5 * s {
                put(a, b, s, t + (railh - s) / 2.0, t + (railh + s) / 2.0, &mut out);
            }
        }
    }
    out
}

/// Boxes joined into one closed surface of quads (`unionBoxes`).
pub fn union_boxes(boxes: &[Box6]) -> Surface {
    let axis = |a: usize| -> Vec<f64> {
        let mut all: Vec<f64> = boxes.iter().flat_map(|b| [b[2 * a], b[2 * a + 1]]).collect();
        all.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let mut at: Vec<f64> = Vec::new();
        for v in all {
            if at.last().is_none_or(|l| v - l > SNAP) {
                at.push(v);
            }
        }
        at
    };
    let c = [axis(0), axis(1), axis(2)];
    let index = |a: usize, v: f64| -> usize {
        let (mut lo, mut hi) = (0usize, c[a].len().saturating_sub(1));
        while lo < hi {
            let m = (lo + hi + 1) >> 1;
            if c[a][m] <= v + SNAP / 2.0 {
                lo = m;
            } else {
                hi = m - 1;
            }
        }
        lo
    };
    let n: Vec<usize> = c.iter().map(|x| x.len().saturating_sub(1)).collect();
    let s = [1usize, n[0], n[0] * n[1]];
    let mut full = vec![0u8; n[0] * n[1] * n[2]];
    for b in boxes {
        let (x0, x1, y0, y1, z0, z1) = (index(0, b[0]), index(0, b[1]), index(1, b[2]), index(1, b[3]), index(2, b[4]), index(2, b[5]));
        for z in z0..z1 {
            for y in y0..y1 {
                if x1 > x0 {
                    let lo = x0 + s[1] * y + s[2] * z;
                    for cell in full.iter_mut().skip(lo).take(x1 - x0) {
                        *cell = 1;
                    }
                }
            }
        }
    }
    let size = |a: usize, i: usize| c[a][i + 1] - c[a][i];
    let mut changed = true;
    while changed {
        changed = false;
        for a in 0..3 {
            let (u, v) = ((a + 1) % 3, (a + 2) % 3);
            for k in 0..n[a] {
                for j in 1..n[v] {
                    for i in 1..n[u] {
                        let c11 = k * s[a] + i * s[u] + j * s[v];
                        let (c00, c10, c01) = (c11 - s[u] - s[v], c11 - s[v], c11 - s[u]);
                        if full[c00] != full[c11] || full[c10] != full[c01] || full[c00] == full[c10] {
                            continue;
                        }
                        let pair: [(usize, usize, usize); 2] =
                            if full[c00] != 0 { [(c10, i, j - 1), (c01, i - 1, j)] } else { [(c00, i - 1, j - 1), (c11, i, j)] };
                        let area = |q: (usize, usize, usize)| size(u, q.1) * size(v, q.2);
                        let pick = if area(pair[0]) <= area(pair[1]) { pair[0].0 } else { pair[1].0 };
                        full[pick] = 1;
                        changed = true;
                    }
                }
            }
        }
    }
    let (w, h) = (c[0].len(), c[1].len());
    let mut seen: HashMap<usize, usize> = HashMap::new();
    let mut out = Surface::default();
    let mut point = |g3: [usize; 3], out: &mut Surface| -> usize {
        let key = g3[0] + w * (g3[1] + h * g3[2]);
        if let Some(id) = seen.get(&key) {
            return *id;
        }
        let id = out.pts.len();
        seen.insert(key, id);
        out.pts.push([c[0][g3[0]], c[1][g3[1]], c[2][g3[2]]]);
        id
    };
    for z in 0..n[2] {
        for y in 0..n[1] {
            for x in 0..n[0] {
                let at = [x, y, z];
                let cell = x + s[1] * y + s[2] * z;
                if full[cell] == 0 {
                    continue;
                }
                for a in 0..3 {
                    let (u, v) = ((a + 1) % 3, (a + 2) % 3);
                    for up in [0usize, 1] {
                        let nb_in = if up == 1 { at[a] + 1 < n[a] } else { at[a] > 0 };
                        if nb_in && full[if up == 1 { cell + s[a] } else { cell - s[a] }] != 0 {
                            continue;
                        }
                        let mut quad: Vec<usize> = Vec::with_capacity(4);
                        for (du, dv) in [(0usize, 0usize), (1, 0), (1, 1), (0, 1)] {
                            let mut g3 = at;
                            g3[a] += up;
                            g3[u] += du;
                            g3[v] += dv;
                            quad.push(point(g3, &mut out));
                        }
                        if up == 0 {
                            quad.reverse();
                        }
                        out.faces.push(quad);
                    }
                }
            }
        }
    }
    out
}

/// `deckSolid`: centred on x = 0, y = 0, standing on z = 0.
pub fn deck_solid(p: &Sizes) -> Surface {
    let s = union_boxes(&deck_boxes(p));
    let (l, w) = (g(p, "length"), g(p, "width"));
    Surface { pts: s.pts.iter().map(|q| [q[0] - l / 2.0, q[1] - w / 2.0, q[2]]).collect(), faces: s.faces }
}

/// The parts thinner than the smallest printable size: `(part, size)` (`deckThin`).
pub fn deck_thin(p: &Sizes) -> Vec<(&'static str, f64)> {
    let mut out = Vec::new();
    let low = g(p, "minprint") - 1e-12;
    if g(p, "bar") < low && (deck_plan(p).bars != 0.0 || DECK_EDGES.iter().any(|e| g(p, &format!("toe{e}")) != 0.0)) {
        out.push(("bar", g(p, "bar")));
    }
    if g(p, "railsize") < low && DECK_EDGES.iter().any(|e| g(p, &format!("rail{e}")) != 0.0) {
        out.push(("rail", g(p, "railsize")));
    }
    out
}
