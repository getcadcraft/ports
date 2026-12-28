//! section-cut-priority.js — where two cut elements overlap in a section, the stronger one is drawn whole and the other stops at it
//! (0.14 MW.495): [`CATEGORY_PRIORITY`], [`cut_priority`], [`resolve_cuts`], [`category_of_class`], [`resolve_view_cuts`]; with the
//! two polygon helpers of walls/layerjoin.js it needs ([`subtract_convex`], [`segment_outside`]).
//!
//! Not ported: the `joins` branch of both resolvers (the pairs joined by joins-draw.js `joinSectionCuts`, which stands on
//! joins-draw.js, not in the tree) and, in `resolveViewCuts`, the per-layer polygons, hatches and boundaries of a cut that has layers
//! (they call a hatch clipper the page passes in).

use std::collections::{HashMap, HashSet};

use crate::draw::m::{self, V2, cross, dist, sub};

/// `CATEGORY_PRIORITY`: the start values, the higher number is drawn whole.
pub const CATEGORY_PRIORITY: [(&str, f64); 8] = [
    ("column", 900.0),
    ("beam", 800.0),
    ("structuralFloor", 700.0),
    ("wall", 600.0),
    ("floor", 500.0),
    ("roof", 500.0),
    ("finish", 200.0),
    ("other", 400.0),
];
pub const PRIORITY_MAX: f64 = 999.0;

fn category_value(c: &str) -> f64 {
    CATEGORY_PRIORITY.iter().find(|(k, _)| *k == c).map_or(400.0, |(_, v)| *v)
}
/// `num(v)`: a finite number clamped to 0..999 and rounded, else None.
fn num(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite()).map(|x| m::min(PRIORITY_MAX, m::max(0.0, m::round(x))))
}

/// The element a face stands for: `{ key, category, typeKey, priority }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub key: Option<String>,
    pub category: Option<String>,
    pub type_key: Option<String>,
    pub priority: Option<f64>,
}

/// `cutPriority(el, types, cats)`: the element's own value, else its type's, else its category's start value.
pub fn cut_priority(el: Option<&Element>, types: Option<&HashMap<String, f64>>, cats: Option<&HashMap<String, f64>>) -> f64 {
    let Some(el) = el else { return category_value("other") };
    if let Some(own) = num(el.priority) {
        return own;
    }
    if let (Some(k), Some(t)) = (&el.type_key, types)
        && let Some(v) = num(t.get(k).copied())
    {
        return v;
    }
    if let (Some(c), Some(cs)) = (&el.category, cats)
        && let Some(v) = num(cs.get(c).copied())
    {
        return v;
    }
    el.category.as_deref().map_or(category_value("other"), category_value)
}

/// A face: `{ element, category?, priority?, typeKey?, loops }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    pub element: Option<Element>,
    pub category: Option<String>,
    pub priority: Option<f64>,
    pub type_key: Option<String>,
    pub loops: Vec<Vec<V2>>,
}

fn bbox(p: &[V2]) -> [f64; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for q in p {
        if q[0] < x0 {
            x0 = q[0];
        }
        if q[0] > x1 {
            x1 = q[0];
        }
        if q[1] < y0 {
            y0 = q[1];
        }
        if q[1] > y1 {
            y1 = q[1];
        }
    }
    [x0, y0, x1, y1]
}
fn meet(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] - 1e-6 && b[0] < a[2] - 1e-6 && a[1] < b[3] - 1e-6 && b[1] < a[3] - 1e-6
}
fn convex(p: &[V2]) -> bool {
    let n = p.len();
    let mut s = 0.0;
    for i in 0..n {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        let z = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if z.abs() < 1e-9 {
            continue;
        }
        if s == 0.0 {
            s = m::sign(z);
        } else if m::sign(z) != s {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------------- walls/layerjoin.js

fn lerp(a: V2, b: V2, k: f64) -> V2 {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}
fn area_l(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        s += cross(p[i], p[(i + 1) % p.len()]);
    }
    s / 2.0
}
fn tidy(p: Vec<V2>) -> Vec<V2> {
    let mut out: Vec<V2> = Vec::new();
    for q in p {
        if out.last().is_none_or(|l| dist(*l, q) > 1e-9) {
            out.push(q);
        }
    }
    if out.len() > 1 && dist(out[0], out[out.len() - 1]) <= 1e-9 {
        out.pop();
    }
    out
}
fn ccw(p: &[V2]) -> Vec<V2> {
    let mut v = p.to_vec();
    if area_l(p) < 0.0 {
        v.reverse();
    }
    v
}
/// `clipHalf(poly, a, b, keep)`: the part of poly on the left (keep = 1) or right (keep = -1) of the line a to b.
fn clip_half(poly: &[V2], a: V2, b: V2, keep: f64) -> Vec<V2> {
    let d = sub(b, a);
    let side = |q: V2| keep * cross(d, sub(q, a));
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp >= -1e-9 {
            out.push(p);
        }
        if (sp > 1e-9 && sq < -1e-9) || (sp < -1e-9 && sq > 1e-9) {
            out.push(lerp(p, q, sp / (sp - sq)));
        }
    }
    tidy(out)
}
/// `subtractConvex(poly, cut)`: poly minus the convex polygon `cut`, as polygons.
pub fn subtract_convex(poly: &[V2], cut: &[V2]) -> Vec<Vec<V2>> {
    let c = ccw(cut);
    let mut out = Vec::new();
    let mut rest = poly.to_vec();
    let mut i = 0;
    while i < c.len() && rest.len() >= 3 {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        let outer = clip_half(&rest, a, b, -1.0);
        if outer.len() >= 3 && area_l(&outer).abs() > 1e-6 {
            out.push(outer);
        }
        rest = clip_half(&rest, a, b, 1.0);
        if area_l(&rest).abs() <= 1e-6 {
            rest = Vec::new();
        }
        i += 1;
    }
    out
}
/// `segmentOutside([p, q], cut)`: the parts of the segment outside the convex polygon `cut` (its edge counts as inside).
pub fn segment_outside(seg: [V2; 2], cut: &[V2]) -> Vec<[V2; 2]> {
    let [p, q] = seg;
    let c = ccw(cut);
    let d = sub(q, p);
    let (mut t0, mut t1) = (0.0, 1.0);
    for i in 0..c.len() {
        let a = c[i];
        let e = sub(c[(i + 1) % c.len()], a);
        let hl = m::hypot(e[0], e[1]);
        let l = if hl != 0.0 && !hl.is_nan() { hl } else { 1.0 };
        let (sp, sd) = (cross(e, sub(p, a)) / l, cross(e, d) / l);
        if sd.abs() < 1e-12 {
            if sp < -1e-6 {
                return vec![seg];
            }
            continue;
        }
        let t = (-1e-6 - sp) / sd;
        if sd > 0.0 {
            t0 = m::max(t0, t);
        } else {
            t1 = m::min(t1, t);
        }
        if t0 >= t1 {
            return vec![seg];
        }
    }
    let mut out = Vec::new();
    let len = m::hypot(d[0], d[1]);
    if t0 * len > 1e-6 {
        out.push([p, lerp(p, q, t0)]);
    }
    if (1.0 - t1) * len > 1e-6 {
        out.push([lerp(p, q, t1), q]);
    }
    out
}

// ------------------------------------------------------------------------------------------------ section-cut-priority.js

fn key_of(f: &Face) -> String {
    f.element.as_ref().and_then(|e| e.key.clone()).unwrap_or_else(|| "undefined".to_string())
}

/// `resolveCuts(faces, { use, types, cats, skip })` (no joins): faces with the weaker polygons cut back.
pub fn resolve_cuts(
    faces: &[Face],
    use_it: bool,
    types: Option<&HashMap<String, f64>>,
    cats: Option<&HashMap<String, f64>>,
    skip: Option<&HashSet<String>>,
) -> Vec<Face> {
    let mut list: Vec<Face> = faces.to_vec();
    if !use_it || list.len() < 2 {
        return list;
    }
    let pri: Vec<f64> = list
        .iter()
        .map(|f| {
            let mut el = f.element.clone().unwrap_or_default();
            if f.priority.is_some() {
                el.priority = f.priority;
            }
            el.category = f.category.clone().or(el.category);
            el.type_key = f.type_key.clone().or(el.type_key);
            cut_priority(Some(&el), types, cats)
        })
        .collect();
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|&a, &b| pri[b].partial_cmp(&pri[a]).unwrap_or(std::cmp::Ordering::Equal));
    let orig: Vec<Vec<(Vec<V2>, [f64; 4])>> = list.iter().map(|f| f.loops.iter().map(|l| (l.clone(), bbox(l))).collect()).collect();
    for wi in 0..order.len() {
        let w = order[wi];
        for &s in &order[..wi] {
            if pri[s] == pri[w] || skip.is_some_and(|k| k.contains(&format!("{}|{}", key_of(&list[s]), key_of(&list[w])))) {
                continue;
            }
            for (cl, cb) in &orig[s] {
                if cl.len() < 3 || !convex(cl) {
                    continue;
                }
                let mut next: Vec<Vec<V2>> = Vec::new();
                for l in &list[w].loops {
                    if !meet(&bbox(l), cb) {
                        next.push(l.clone());
                        continue;
                    }
                    next.extend(subtract_convex(l, cl));
                }
                list[w].loops = next;
            }
        }
    }
    list
}

/// `categoryOfClass(cls)`: the category of a cut face from its IFC class.
pub fn category_of_class(cls: &str) -> &'static str {
    if cls.contains("Column") {
        "column"
    } else if cls.contains("Beam") || cls.contains("Member") {
        "beam"
    } else if cls.contains("Wall") {
        "wall"
    } else if cls.contains("Slab") || cls.contains("Footing") || cls.contains("Plate") {
        "structuralFloor"
    } else if cls.contains("Roof") {
        "roof"
    } else if cls.contains("Covering") {
        "finish"
    } else {
        "other"
    }
}

/// A section view's cut: `{ key, cls, typeKey, loops }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewCut {
    pub key: String,
    pub cls: String,
    pub type_key: Option<String>,
    pub loops: Vec<Vec<V2>>,
}

/// `pr` of `resolveViewCuts`: `{ use, own, typeOf, types, cats }` (the `skip` set is the one the joins branch makes).
#[derive(Clone, Debug)]
pub struct ViewPriorities {
    pub use_it: bool,
    pub own: HashMap<String, f64>,
    pub type_of: HashMap<String, String>,
    pub types: Option<HashMap<String, f64>>,
    pub cats: Option<HashMap<String, f64>>,
    pub skip: Option<HashSet<String>>,
}
impl Default for ViewPriorities {
    fn default() -> Self {
        ViewPriorities { use_it: true, own: HashMap::new(), type_of: HashMap::new(), types: None, cats: None, skip: None }
    }
}

/// `resolveViewCuts(cuts, pr)` for cuts with loops only (see the module note).
pub fn resolve_view_cuts(cuts: &[ViewCut], pr: &ViewPriorities) -> Vec<ViewCut> {
    if cuts.len() < 2 || !pr.use_it {
        return cuts.to_vec();
    }
    let faces: Vec<Face> = cuts
        .iter()
        .map(|c| Face {
            element: Some(Element {
                key: if pr.skip.is_some() { Some(c.key.clone()) } else { None },
                category: Some(category_of_class(&c.cls).to_string()),
                type_key: pr.type_of.get(&c.key).cloned().or_else(|| c.type_key.clone()),
                priority: None,
            }),
            category: None,
            priority: pr.own.get(&c.key).copied(),
            type_key: None,
            loops: c.loops.clone(),
        })
        .collect();
    let out = resolve_cuts(&faces, true, pr.types.as_ref(), pr.cats.as_ref(), pr.skip.as_ref());
    cuts.iter().zip(out).map(|(c, o)| ViewCut { loops: o.loops, ..c.clone() }).collect()
}
