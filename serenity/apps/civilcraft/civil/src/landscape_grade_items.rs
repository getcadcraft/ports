//! landscape/grade.js `gradeItems` (0.17.0) with the modules it composes: the grading objects (`landscape_grade::ls_grade_items`),
//! paving / steps / walls (`hardscape::hard_grade_items`), planted areas with a finished level (planted.js `areaGradeItems`), freeform
//! objects that cut the ground (freeform.js `freeformGradeItems`, with `convexHull`, `footprint` and `placed`) and the person's order
//! (stack.js `orderItems`). Each item's `patch` works on a surface and gives the patch as JSON, as the other landscape items do.

use crate::geo::{P2, PZ};
use crate::grading::{Pad, daylight_pad};
use crate::js::{self, J, JsMath, arr, jnum, max, min};
use crate::landscape_grade::{LsGradeItem, ls_grade_items};
use crate::landscape_planting::{clean_order, inside, unit_m};
use crate::tin::Surface;
use serde_json::{Value, json};

fn fn_fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// stack.js `orderItems(items, order)`: the items the order names, in that order, then the others as they were.
pub fn order_items<'a>(items: Vec<LsGradeItem<'a>>, order: Option<&Value>) -> Vec<LsGradeItem<'a>> {
    let ids = clean_order(order);
    let pos = |x: &LsGradeItem<'_>| ids.iter().position(|i| *i == js::string_of(Some(&x.id)));
    let mut known: Vec<(usize, LsGradeItem<'a>)> = Vec::new();
    let mut rest: Vec<LsGradeItem<'a>> = Vec::new();
    for it in items {
        match pos(&it) {
            Some(p) => known.push((p, it)),
            None => rest.push(it),
        }
    }
    known.sort_by_key(|(p, _)| *p);
    known.into_iter().map(|(_, i)| i).chain(rest).collect()
}

/// planted.js `areaGradeItems(ls)`: a planted area with a finished level is flat at that level inside its outline.
pub fn area_grade_items<'a>(ls: Option<&'a Value>) -> Vec<LsGradeItem<'a>> {
    let mut out: Vec<LsGradeItem<'a>> = Vec::new();
    for a in arr(ls.and_then(|l| l.get("areas"))) {
        let Some(level) = a.get("level").filter(|l| !l.is_null()).map(|l| js::number(Some(l))) else { continue };
        let (id, name) = (a.get("id").cloned().unwrap_or(Value::Null), a.get("name").cloned().unwrap_or(Value::Null));
        out.push(LsGradeItem {
            id,
            kind: "ls-planted".into(),
            name,
            patch: Box::new(move |_surf: &Surface| {
                let p: Vec<Value> = arr(a.get("pts")).iter().map(|q| json!({ "x": q.get("x"), "y": q.get("y") })).collect();
                let mut ring: Vec<Value> = p.iter().map(|q| json!({ "x": q["x"], "y": q["y"], "z": jnum(level) })).collect();
                if let Some(f) = ring.first().cloned() {
                    ring.push(f);
                }
                json!({ "problems": [], "region": p, "points": [], "breaklines": [{ "name": a.get("name"), "pts": ring }],
                    "info": { "kind": "planted", "z0": jnum(level) } })
            }),
        });
    }
    out
}

/// freeform.js `convexHull(pts)`: the monotone chain, the points sorted by x then y.
pub fn convex_hull(pts: &[P2]) -> Vec<P2> {
    let mut p: Vec<P2> = pts.to_vec();
    js::sort_by(&mut p, |a, b| {
        let d = a.x - b.x;
        if d != 0.0 { d } else { a.y - b.y }
    });
    let cross = |o: &P2, a: &P2, b: &P2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    if p.len() < 3 {
        return p;
    }
    let mut lo: Vec<P2> = Vec::new();
    let mut hi: Vec<P2> = Vec::new();
    for q in &p {
        while lo.len() >= 2 && lo.get(lo.len() - 2).zip(lo.last()).is_some_and(|(a, b)| cross(a, b, q) <= 0.0) {
            lo.pop();
        }
        lo.push(*q);
    }
    for q in p.iter().rev() {
        while hi.len() >= 2 && hi.get(hi.len() - 2).zip(hi.last()).is_some_and(|(a, b)| cross(a, b, q) <= 0.0) {
            hi.pop();
        }
        hi.push(*q);
    }
    lo.pop();
    hi.pop();
    lo.extend(hi);
    lo
}

fn positions(rec: &Value) -> Vec<f64> {
    arr(rec.get("mesh").and_then(|m| m.get("positions"))).iter().map(|v| js::number(Some(v))).collect()
}

/// freeform.js `toWorld(rec, units)`: mm (mesh) → project coordinates, turned by `at.rot` about the insertion point.
fn to_world(rec: &Value, units: &str) -> impl Fn(f64, f64) -> P2 {
    let k = 1.0 / (1000.0 * unit_m(units));
    let at = rec.get("at");
    let g = |key: &str| js::number(at.and_then(|a| a.get(key)));
    let (ax, ay, rot) = (g("x"), g("y"), g("rot"));
    let a = (rot * std::f64::consts::PI) / 180.0;
    let (c, s) = (a.jcos(), a.jsin());
    move |x: f64, y: f64| P2 { x: ax + (x * c - y * s) * k, y: ay + (x * s + y * c) * k }
}

/// freeform.js `footprint(rec, units)`: the convex hull of the mesh's plan, in project coordinates.
pub fn footprint(rec: &Value, units: &str) -> Vec<P2> {
    let w = to_world(rec, units);
    let pos = positions(rec);
    let plan: Vec<P2> = pos.chunks(3).filter(|c| c.len() == 3).map(|c| P2 { x: c[0], y: c[1] }).collect();
    convex_hull(&plan).iter().map(|p| w(p.x, p.y)).collect()
}

/// What `placed` gives: where the object sits.
#[derive(Clone, Debug)]
pub struct Placed {
    pub base: f64,
    pub positions: Vec<f64>,
    pub footprint: Vec<P2>,
    pub below_ground: f64,
}

/// freeform.js `placed(rec, surface, units)`: follow = the lowest ground under the footprint (corners, edge midpoints, centre); cut =
/// `baseZ` (or the mean).
pub fn placed(rec: &Value, surface: Option<&Surface>, units: &str) -> Placed {
    let fp = footprint(rec, units);
    let um = unit_m(units);
    let mut zs: Vec<f64> = Vec::new();
    let at = rec.get("at");
    let (ax, ay) = (js::number(at.and_then(|a| a.get("x"))), js::number(at.and_then(|a| a.get("y"))));
    if let Some(s) = surface {
        for i in 0..fp.len() {
            let (Some(p), Some(q)) = (fp.get(i), fp.get((i + 1) % fp.len())) else { continue };
            for r in [*p, P2 { x: (p.x + q.x) / 2.0, y: (p.y + q.y) / 2.0 }] {
                if let Some(z) = s.elevation_at(r.x, r.y, 1e-6) {
                    zs.push(z);
                }
            }
        }
        if let Some(cz) = s.elevation_at(ax, ay, 1e-6) {
            zs.push(cz);
        }
    }
    let (g_min, g_mean) = if zs.is_empty() {
        (0.0, 0.0)
    } else {
        (zs.iter().fold(f64::INFINITY, |a, b| min(a, *b)), zs.iter().sum::<f64>() / zs.len() as f64)
    };
    let pos = positions(rec);
    let zmin = pos.iter().skip(2).step_by(3).fold(f64::INFINITY, |a, b| min(a, *b)) / 1000.0 / um;
    let is_cut = rec.get("base").and_then(Value::as_str) == Some("cut");
    let base = if is_cut { fn_fin(rec.get("baseZ")).unwrap_or(g_mean) } else { g_min };
    let w = to_world(rec, units);
    let mut out: Vec<f64> = Vec::new();
    for c in pos.chunks(3).filter(|c| c.len() == 3) {
        let q = w(c[0], c[1]);
        out.extend([q.x, q.y, base + c[2] / 1000.0 / um - zmin]);
    }
    // below the existing ground (follow): sampled on a grid over the footprint, an estimate
    let mut below = 0.0;
    if let Some(s) = surface.filter(|_| rec.get("base").and_then(Value::as_str) == Some("follow")) {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in &fp {
            x0 = min(x0, p.x);
            y0 = min(y0, p.y);
            x1 = max(x1, p.x);
            y1 = max(y1, p.y);
        }
        let cell = max(max((x1 - x0) / 40.0, (y1 - y0) / 40.0), 1e-6);
        let mut x = x0 + cell / 2.0;
        while x < x1 {
            let mut y = y0 + cell / 2.0;
            while y < y1 {
                if inside(x, y, &fp)
                    && let Some(g) = s.elevation_at(x, y, 1e-6)
                    && g > base
                {
                    below += (g - base) * cell * cell;
                }
                y += cell;
            }
            x += cell;
        }
        below *= um.powi(3);
    }
    Placed { base, positions: out, footprint: fp, below_ground: below }
}

/// freeform.js `freeformGradeItems(ls, units)`: the objects set to cut into the ground, each a pad at its base level.
pub fn freeform_grade_items<'a>(ls: Option<&'a Value>, units: &'a str) -> Vec<LsGradeItem<'a>> {
    let mut out: Vec<LsGradeItem<'a>> = Vec::new();
    for f in arr(ls.and_then(|l| l.get("freeform"))) {
        if f.get("base").and_then(Value::as_str) != Some("cut") {
            continue;
        }
        let (id, name) = (f.get("id").cloned().unwrap_or(Value::Null), f.get("name").cloned().unwrap_or(Value::Null));
        out.push(LsGradeItem {
            id,
            kind: "ls-freeform".into(),
            name,
            patch: Box::new(move |surf: &Surface| {
                let pl = placed(f, Some(surf), units);
                let z = pl.base;
                let pad = Pad {
                    pts: pl.footprint.iter().map(|p| PZ { x: p.x, y: p.y, z: None }).collect(),
                    z,
                    cut: js::number(f.get("cut")),
                    fill: js::number(f.get("fill")),
                    ..Pad::default()
                };
                let dl = daylight_pad(surf, &pad);
                let dj = dl.j();
                if !dl.problems.is_empty() || dl.rays.is_empty() {
                    return json!({ "problems": dl.problems, "region": null, "points": [], "breaklines": [], "info": dj });
                }
                let p3 = |x: f64, y: f64, z: f64| json!({ "x": jnum(x), "y": jnum(y), "z": jnum(z) });
                let nm = js::string_of(f.get("name"));
                let mut ring: Vec<Value> = dl.poly.iter().map(|p| p3(p.x, p.y, z)).collect();
                if let Some(p) = dl.poly.first() {
                    ring.push(p3(p.x, p.y, z));
                }
                let mut day: Vec<Value> = dl.daylight.iter().map(|p| p3(p.x, p.y, p.z)).collect();
                if let Some(p) = dl.daylight.first() {
                    day.push(p3(p.x, p.y, p.z));
                }
                let mut bl = vec![json!({ "name": nm, "pts": ring }), json!({ "name": format!("{nm} daylight"), "pts": day })];
                for r in &dl.rays {
                    if r.d > 1e-6 {
                        bl.push(json!({ "name": "slope", "pts": [p3(r.x0, r.y0, z), p3(r.x, r.y, r.z)] }));
                    }
                }
                json!({ "problems": [], "region": dl.daylight.iter().map(|p| p3(p.x, p.y, p.z)).collect::<Vec<_>>(), "points": [],
                    "breaklines": bl, "info": { "kind": "freeform", "z": jnum(z) } })
            }),
        });
    }
    out
}

/// grade.js `gradeItems(ls, units, { roads })`: gradedSurface items for the landscape grading objects, paving and walls, planted areas
/// with a finished level and freeform objects that cut, in the stack's order (`ls.stack`; else the order they come in).
pub fn grade_items<'a>(ls: Option<&'a Value>, units: &'a str, roads: Option<&'a dyn Fn() -> Vec<Vec<P2>>>) -> Vec<LsGradeItem<'a>> {
    let mut out: Vec<LsGradeItem<'a>> = ls_grade_items(ls, units);
    for h in crate::hardscape::hard_grade_items(ls, units, roads) {
        let patch = h.patch;
        out.push(LsGradeItem {
            id: h.id,
            kind: h.kind.to_string(),
            name: h.name,
            patch: Box::new(move |surf: &Surface| patch(Some(&|x: f64, y: f64| surf.elevation_at(x, y, 1e-6)))),
        });
    }
    out.extend(area_grade_items(ls));
    out.extend(freeform_grade_items(ls, units));
    order_items(out, ls.and_then(|l| l.get("stack")))
}
