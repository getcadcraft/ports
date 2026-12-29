//! landscape/grade.js (0.17.0) — the Landscape workspace's grading front end: `cleanGrading` (untrusted list), the patches of a swale and
//! a grading area, the platform / berm / swale / area items for `gradedSurface` (`ls_grade_items`), and what is read off the surface:
//! slope classes, flow arrows, ponding (priority-flood) and the plan items (L-GRAD-*). `planeZ` / `meanGround` are in hardscape.rs.
//! Patches and plan items are JSON in the JavaScript's shape.

#![allow(
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use crate::geo::{P2, P3, PZ};
use crate::grading::{Pad, cast_slope, daylight_pad};
use crate::hardscape::{clean_link, mean_ground, plane_z};
use crate::i18n::{F, t17 as t};
use crate::js::{self, JsMath, arr, hypot, jnum, max, min, truthy};
use crate::tin::{Surface, point_in_poly, poly_area};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub const KINDS: [&str; 4] = ["platform", "berm", "swale", "area"];
pub const MAX_GRADING: usize = 500;

fn fin(v: Option<&Value>) -> Option<f64> {
    js::fin(v)
}
fn num(v: Option<&Value>) -> f64 {
    js::numf(v)
}
/// `str(v, n)`: text with the control characters turned to spaces, cut to n.
fn clean_str(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::to_js_string(x),
    };
    js::slice16(&js::strip_controls(&s, " "), n)
}
/// `XY(q)`: a place with finite coordinates under 1e9, or none.
fn xy(q: &Value) -> Option<Value> {
    let (x, y) = (fin(q.get("x"))?, fin(q.get("y"))?);
    (x.abs() < 1e9 && y.abs() < 1e9).then(|| json!({ "x": jnum(x), "y": jnum(y) }))
}
fn pos(v: Option<&Value>, d: f64, mx: f64) -> f64 {
    match fin(v) {
        Some(x) if x > 0.0 && x <= mx => x,
        _ => d,
    }
}
/// `/^<p>\d{1,max}$/.test(String(v))`.
fn id_like(v: Option<&Value>, p: char, max_digits: usize) -> bool {
    let s = match v {
        None => "undefined".to_string(),
        Some(x) => js::to_js_string(x),
    };
    let mut c = s.chars();
    c.next() == Some(p) && {
        let rest: Vec<char> = c.collect();
        (1..=max_digits).contains(&rest.len()) && rest.iter().all(char::is_ascii_digit)
    }
}
fn p2s(v: Option<&Value>) -> Vec<P2> {
    arr(v).iter().map(|p| P2 { x: num(p.get("x")), y: num(p.get("y")) }).collect()
}

/// `defaults(units)`: side slopes 3:1, swale 1 ft / 0.3 m deep, 2 ft / 0.6 m bottom, berm 3 ft / 1 m high.
pub fn defaults(units: &str) -> Value {
    let m = units == "m";
    json!({ "cut": 3, "fill": 3, "side": 3, "depth": if m { 0.3 } else { 1.0 }, "bottom": if m { 0.6 } else { 2.0 }, "height": if m { 1.0 } else { 3.0 } })
}

/// `cleanGrading(list, units)` (untrusted).
pub fn clean_grading(list: Option<&Value>, units: &str) -> Vec<Value> {
    let d = defaults(units);
    let dn = |k: &str| num(d.get(k));
    let mut out: Vec<Value> = Vec::new();
    let Some(Value::Array(list)) = list else { return out };
    for g in list.iter().take(MAX_GRADING) {
        let kind = g.get("kind").and_then(Value::as_str).unwrap_or("");
        if !g.is_object() || !KINDS.contains(&kind) || !id_like(g.get("id"), 'l', 16) {
            continue;
        }
        let pts: Vec<Value> = match g.get("pts") {
            Some(Value::Array(a)) => a.iter().take(5000).filter_map(xy).collect(),
            _ => Vec::new(),
        };
        let lk = clean_link(g.get("link"));
        let nm = clean_str(g.get("name"), 120);
        let mut base = json!({ "id": g.get("id"), "kind": kind, "name": if nm.is_empty() { t(&format!("ls.g.{kind}"), &[]) } else { nm }, "pts": pts });
        if let Some(lk) = lk {
            base["link"] = lk;
        }
        let with = |extra: Value| -> Value {
            let mut b = base.clone();
            if let (Some(bm), Some(em)) = (b.as_object_mut(), extra.as_object()) {
                for (k, v) in em {
                    bm.insert(k.clone(), v.clone());
                }
            }
            b
        };
        if kind == "swale" {
            if pts.len() < 2 {
                continue;
            }
            let bottom = match fin(g.get("bottom")) {
                Some(b) if (0.0..=1000.0).contains(&b) => b,
                _ => dn("bottom"),
            };
            let fall = match fin(g.get("fall")) {
                Some(f) if f > 0.0 && f <= 100.0 => jnum(f),
                _ => Value::Null,
            };
            out.push(with(json!({ "depth": pos(g.get("depth"), dn("depth"), 100.0), "bottom": bottom, "side": pos(g.get("side"), dn("side"), 100.0), "fall": fall })));
            continue;
        }
        if pts.len() < 3 {
            continue;
        }
        if kind == "platform" {
            let f = g.get("fall").filter(|f| truthy(Some(f)));
            let fall = match f.and_then(|f| fin(f.get("pct")).zip(fin(f.get("dir")))) {
                Some((pct, dir)) if pct > 0.0 && pct <= 100.0 => json!({ "pct": pct, "dir": ((dir % 360.0) + 360.0) % 360.0 }),
                _ => Value::Null,
            };
            let z = match fin(g.get("z")) {
                Some(z) if z.abs() < 1e6 => jnum(z),
                _ => Value::Null,
            };
            let mut e =
                json!({ "z": z, "fall": fall, "cut": pos(g.get("cut"), dn("cut"), 100.0), "fill": pos(g.get("fill"), dn("fill"), 100.0) });
            if let Some(s) = crate::sides::clean_sides(g.get("sides"), units, pts.len()) {
                e["sides"] = s;
            }
            out.push(with(e));
        } else if kind == "berm" {
            let mut e = json!({ "height": pos(g.get("height"), dn("height"), 1000.0), "cut": pos(g.get("cut"), dn("cut"), 100.0), "fill": pos(g.get("fill"), dn("fill"), 100.0) });
            if let Some(s) = crate::sides::clean_sides(g.get("sides"), units, pts.len()) {
                e["sides"] = s;
            }
            out.push(with(e));
        } else {
            let spots: Vec<Value> = match g.get("spots") {
                Some(Value::Array(a)) => a
                    .iter()
                    .take(5000)
                    .filter(|s| xy(s).is_some() && fin(s.get("z")).is_some_and(|z| z.abs() < 1e6) && id_like(s.get("id"), 's', 6))
                    .map(|s| json!({ "id": s.get("id"), "x": s.get("x"), "y": s.get("y"), "z": s.get("z") }))
                    .collect(),
                _ => Vec::new(),
            };
            let contours: Vec<Value> = match g.get("contours") {
                Some(Value::Array(a)) => a
                    .iter()
                    .take(500)
                    .map(|c| {
                        let id = if id_like(c.get("id"), 'c', 6) { c.get("id").cloned().unwrap_or(Value::Null) } else { Value::Null };
                        let z = match fin(c.get("z")) {
                            Some(z) if z.abs() < 1e6 => jnum(z),
                            _ => Value::Null,
                        };
                        let cp: Vec<Value> = match c.get("pts") {
                            Some(Value::Array(p)) => p.iter().take(5000).filter_map(xy).collect(),
                            _ => Vec::new(),
                        };
                        json!({ "id": id, "z": z, "pts": cp })
                    })
                    .filter(|c| !c["id"].is_null() && !c["z"].is_null() && c["pts"].as_array().is_some_and(|p| p.len() >= 2))
                    .collect(),
                _ => Vec::new(),
            };
            out.push(with(json!({ "spots": spots, "contours": contours })));
        }
    }
    out
}

fn fail(key: &str) -> Value {
    json!({ "problems": [t(key, &[])], "region": null, "points": [], "breaklines": [], "info": null })
}
fn pz(x: f64, y: f64, z: f64) -> Value {
    json!({ "x": jnum(x), "y": jnum(y), "z": jnum(z) })
}

/// `swalePatch(surface, swale, units)`: a flat-bottomed channel (or a V when the bottom is 0) along the line, its sides cast to the ground.
pub fn swale_patch(surface: &Surface, sw: &Value, units: &str) -> Value {
    let p = p2s(sw.get("pts"));
    let (depth, bottom, side) = (num(sw.get("depth")), num(sw.get("bottom")), num(sw.get("side")));
    let sw_fall = truthy(sw.get("fall")).then(|| num(sw.get("fall")));
    let mut problems: Vec<String> = Vec::new();
    let mut total = 0.0;
    struct Seg {
        a: P2,
        b: P2,
        l: f64,
        s0: f64,
    }
    let mut segs: Vec<Seg> = Vec::new();
    for i in 0..p.len().saturating_sub(1) {
        let l = hypot(p[i + 1].x - p[i].x, p[i + 1].y - p[i].y);
        if l > 1e-9 {
            segs.push(Seg { a: p[i], b: p[i + 1], l, s0: total });
        }
        total += l;
    }
    if segs.is_empty() {
        return fail("ls.g.err.short");
    }
    let metric = units == "m";
    let step = max(if metric { 0.5 } else { 1.5 }, min(total / 200.0, max(bottom, if metric { 1.0 } else { 3.0 })));
    let mut stations: Vec<f64> = Vec::new();
    let mut s = 0.0;
    while s < total {
        stations.push(s);
        s += step;
    }
    stations.push(total);
    for g in &segs {
        if g.s0 > 0.0 {
            stations.push(g.s0);
        }
    }
    stations.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at = |s: f64| {
        let g = segs.iter().find(|q| s <= q.s0 + q.l + 1e-9).or(segs.last()).unwrap_or(&segs[0]);
        let f = (s - g.s0) / g.l;
        (g.a.x + f * (g.b.x - g.a.x), g.a.y + f * (g.b.y - g.a.y), (g.b.x - g.a.x) / g.l, (g.b.y - g.a.y) / g.l)
    };
    let Some(g0) = surface.elevation_at(p[0].x, p[0].y, 1e-6) else { return fail("ls.g.err.off") };
    let (mut left, mut right, mut bl, mut br, mut cl): (Vec<P3>, Vec<P3>, Vec<P3>, Vec<P3>, Vec<P3>) = Default::default();
    let mut rays: Vec<Value> = Vec::new();
    let mut last = f64::INFINITY;
    for s in stations {
        let (qx, qy, ux, uy) = at(s);
        let Some(gz) = surface.elevation_at(qx, qy, 1e-6) else {
            problems.push(t("ls.g.err.offat", &[("s", F::S(js::to_fixed(s, 1)))]));
            continue;
        };
        let mut zb = match sw_fall {
            Some(f) => g0 - depth - (f / 100.0) * s,
            None => gz - depth,
        };
        if sw_fall.is_none() {
            zb = min(zb, last); // following the ground, the bottom never runs uphill
        }
        last = zb;
        let (nx, ny, h) = (-uy, ux, bottom / 2.0);
        let pl = P3 { x: qx + nx * h, y: qy + ny * h, z: zb };
        let pr = P3 { x: qx - nx * h, y: qy - ny * h, z: zb };
        let rl = cast_slope(surface, P2 { x: pl.x, y: pl.y }, nx, ny, zb, side, side, 1.0, 0.25, 1e4);
        let rr = cast_slope(surface, P2 { x: pr.x, y: pr.y }, -nx, -ny, zb, side, side, 1.0, 0.25, 1e4);
        left.push(P3 { x: rl.x, y: rl.y, z: rl.z });
        right.push(P3 { x: rr.x, y: rr.y, z: rr.z });
        bl.push(pl);
        br.push(pr);
        cl.push(P3 { x: qx, y: qy, z: zb });
        rays.push(js::J::j(&rl));
        rays.push(js::J::j(&rr));
    }
    if left.len() < 2 {
        return if problems.is_empty() {
            fail("ls.g.err.off")
        } else {
            json!({ "problems": problems, "region": null, "points": [], "breaklines": [], "info": null })
        };
    }
    let mut region: Vec<P3> = left.clone();
    region.extend(right.iter().rev().copied());
    if poly_area(&region).abs() < 1e-9 {
        return fail("ls.g.err.flat");
    }
    let v = |l: &[P3]| -> Value { json!(l.iter().map(|q| pz(q.x, q.y, q.z)).collect::<Vec<_>>()) };
    let one = |q: &P3| pz(q.x, q.y, q.z);
    let mut breaklines = vec![json!({ "name": "swale-left", "pts": v(&left) }), json!({ "name": "swale-right", "pts": v(&right) })];
    let flat_bottom = bottom > 1e-6;
    if flat_bottom {
        breaklines.push(json!({ "name": "swale-bottom-left", "pts": v(&bl) }));
        breaklines.push(json!({ "name": "swale-bottom-right", "pts": v(&br) }));
    } else {
        breaklines.push(json!({ "name": "swale-bottom", "pts": v(&cl) }));
    }
    let end = |i: usize| {
        let mut e = vec![one(&left[i])];
        if flat_bottom {
            e.push(one(&bl[i]));
            e.push(one(&br[i]));
        } else {
            e.push(one(&cl[i]));
        }
        e.push(one(&right[i]));
        json!({ "name": "swale-end", "pts": e })
    };
    breaklines.push(end(0));
    breaklines.push(end(left.len() - 1));
    let fall_at = if cl.len() > 1 { (cl[0].z - cl[cl.len() - 1].z) / total } else { 0.0 };
    json!({ "problems": [], "region": v(&region), "points": [], "breaklines": breaklines,
        "info": { "kind": "swale", "bottom": v(&cl), "left": v(&left), "right": v(&right), "rays": rays, "length": jnum(total), "fallAt": jnum(fall_at), "offNotes": problems } })
}

/// `areaPatch(surface, a)`: inside its outline the surface is rebuilt from the edge (on the ground below it), the spots and contours.
pub fn area_patch(surface: &Surface, a: &Value) -> Value {
    let pts = p2s(a.get("pts"));
    let mut edge: Vec<P3> = Vec::new();
    let sq = poly_area(&pts).abs().sqrt();
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
        let n = max(1.0, (hypot(q.x - p.x, q.y - p.y) / max(1e-6, sq / 20.0)).ceil());
        let mut k = 0.0;
        while k < n {
            let x = p.x + ((q.x - p.x) * k) / n;
            let y = p.y + ((q.y - p.y) * k) / n;
            let Some(z) = surface.elevation_at(x, y, 1e-6) else { return fail("ls.g.err.off") };
            edge.push(P3 { x, y, z });
            k += 1.0;
        }
    }
    let inside = |x: f64, y: f64| point_in_poly(x, y, &pts);
    let spots: Vec<Value> = arr(a.get("spots"))
        .iter()
        .filter(|s| inside(num(s.get("x")), num(s.get("y"))))
        .map(|s| json!({ "x": s.get("x"), "y": s.get("y"), "z": s.get("z") }))
        .collect();
    let contours: Vec<Value> = arr(a.get("contours"))
        .iter()
        .map(|c| {
            let z = num(c.get("z"));
            let cp: Vec<Value> = arr(c.get("pts"))
                .iter()
                .filter(|p| inside(num(p.get("x")), num(p.get("y"))))
                .map(|p| json!({ "x": p.get("x"), "y": p.get("y"), "z": jnum(z) }))
                .collect();
            json!({ "name": format!("contour {}", js::num_to_string(z)), "pts": cp })
        })
        .filter(|c| c["pts"].as_array().is_some_and(|p| p.len() >= 2))
        .collect();
    let mut ring: Vec<Value> = edge.iter().map(|q| pz(q.x, q.y, q.z)).collect();
    if let Some(f) = ring.first().cloned() {
        ring.push(f);
    }
    let mut breaklines = vec![json!({ "name": a.get("name"), "pts": ring })];
    breaklines.extend(contours.iter().cloned());
    json!({ "problems": [], "region": arr(a.get("pts")).iter().map(|p| json!({ "x": p.get("x"), "y": p.get("y") })).collect::<Vec<_>>(), "points": spots,
        "breaklines": breaklines, "info": { "kind": "area", "spots": spots.len(), "contours": contours.len() } })
}

/// An item of the graded surface made of a landscape grading object: its patch on a surface.
pub struct LsGradeItem<'a> {
    pub id: Value,
    pub kind: String,
    pub name: Value,
    pub patch: Box<dyn Fn(&Surface) -> Value + 'a>,
}

/// `gradeItems(ls, units)` for the grading objects of the landscape (the platform, berm, swale and area ones), in their order. The
/// paving / planted / freeform items and the stack order that `gradeItems` adds after them are not here.
pub fn ls_grade_items<'a>(ls: Option<&'a Value>, units: &'a str) -> Vec<LsGradeItem<'a>> {
    let mut out: Vec<LsGradeItem<'a>> = Vec::new();
    for g in arr(ls.and_then(|l| l.get("grading"))) {
        let kind = g.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
        let (id, name) = (g.get("id").cloned().unwrap_or(Value::Null), g.get("name").cloned().unwrap_or(Value::Null));
        if kind == "swale" {
            out.push(LsGradeItem { id, kind: "ls-swale".into(), name, patch: Box::new(move |surf| swale_patch(surf, g, units)) });
            continue;
        }
        if kind == "area" {
            out.push(LsGradeItem { id, kind: "ls-area".into(), name, patch: Box::new(move |surf| area_patch(surf, g)) });
            continue;
        }
        let k2 = kind.clone();
        out.push(LsGradeItem {
            id,
            kind: format!("ls-{kind}"),
            name,
            patch: Box::new(move |surf| {
                let pts = p2s(g.get("pts"));
                let ground = |x: f64, y: f64| surf.elevation_at(x, y, 1e-6);
                let Some(mg) = mean_ground(Some(&ground), &pts) else { return fail("ls.g.err.off") };
                let z0 = if k2 == "berm" { mg + num(g.get("height")) } else { fin(g.get("z")).unwrap_or(mg) };
                let corners: Vec<P3> = if k2 == "platform" {
                    let fall = g.get("fall").filter(|f| f.is_object()).map(|f| (num(f.get("pct")), num(f.get("dir"))));
                    plane_z(&pts, z0, fall)
                } else {
                    pts.iter().map(|p| P3 { x: p.x, y: p.y, z: z0 }).collect()
                };
                let pad = Pad {
                    pts: corners.iter().map(|c| PZ { x: c.x, y: c.y, z: Some(c.z) }).collect(),
                    z: z0,
                    cut: num(g.get("cut")),
                    fill: num(g.get("fill")),
                    sides: g.get("sides").cloned().filter(|s| truthy(Some(s))).unwrap_or(Value::Null),
                    id: g.get("id").cloned().unwrap_or(Value::Null),
                    name: js::string_of(g.get("name")),
                    about: json!({ "kind": "ls-grade", "id": g.get("id") }),
                    ..Pad::default()
                };
                let dl = daylight_pad(surf, &pad);
                let dj = js::J::j(&dl);
                if !dl.problems.is_empty() || dl.rays.is_empty() {
                    let problems = if dl.problems.is_empty() { vec![t("grade.none", &[])] } else { dl.problems.clone() };
                    return json!({ "problems": problems, "region": null, "points": [], "breaklines": [], "info": dj });
                }
                let zv = |p: &PZ| p.z.filter(|z| z.is_finite()).unwrap_or(z0);
                let mut ring: Vec<Value> = dl.poly.iter().map(|p| pz(p.x, p.y, zv(p))).collect();
                if let Some(f) = dl.poly.first() {
                    ring.push(pz(f.x, f.y, zv(f)));
                }
                let mut day: Vec<Value> = dl.daylight.iter().map(|p| pz(p.x, p.y, p.z)).collect();
                if let Some(f) = dl.daylight.first() {
                    day.push(pz(f.x, f.y, f.z));
                }
                let nm = js::string_of(g.get("name"));
                let mut bl = vec![json!({ "name": nm, "pts": ring }), json!({ "name": format!("{nm} daylight"), "pts": day })];
                for r in &dl.rays {
                    if r.d > 1e-6 {
                        bl.push(json!({ "name": "slope", "pts": [pz(r.x0, r.y0, r.z0.unwrap_or(z0)), pz(r.x, r.y, r.z)] }));
                    }
                }
                let mut info = dj;
                info["z"] = jnum(z0);
                info["kind"] = json!(k2);
                json!({ "problems": [], "region": dl.daylight.iter().map(|p| pz(p.x, p.y, p.z)).collect::<Vec<_>>(), "points": [], "breaklines": bl, "info": info })
            }),
        });
    }
    out
}

/// `slopeClasses(surface, limits)`: triangles by gradient (cls 0 = flatter than limits[0], k = steeper than limits[k-1]).
pub fn slope_classes(surface: &Surface, limits: &[f64]) -> Value {
    let mut counts = vec![0u64; limits.len() + 1];
    let mut area = vec![0.0f64; limits.len() + 1];
    let mut out: Vec<Value> = Vec::new();
    for k in 0..surface.n_t {
        let s = surface.slope_of(k).slope;
        let mut c = 0;
        while c < limits.len() && s > limits[c] + 1e-12 {
            c += 1;
        }
        let (a, b, d) = (surface.tris.g(3 * k) as usize, surface.tris.g(3 * k + 1) as usize, surface.tris.g(3 * k + 2) as usize);
        let (x, y) = (&surface.x, &surface.y);
        let ar = ((x.g(b) - x.g(a)) * (y.g(d) - y.g(a)) - (y.g(b) - y.g(a)) * (x.g(d) - x.g(a))).abs() / 2.0;
        counts[c] += 1;
        area[c] += ar;
        let pt = |i: usize| json!({ "x": jnum(x.g(i) + surface.ox), "y": jnum(y.g(i) + surface.oy) });
        out.push(json!({ "cls": c, "slope": jnum(s), "pts": [pt(a), pt(b), pt(d)] }));
    }
    json!({ "counts": counts, "area": area.iter().map(|v| jnum(*v)).collect::<Vec<_>>(), "tris": out })
}

/// `flowArrows(surface, spacing, { max, minSlope })`: downhill arrows on a grid of `spacing`.
pub fn flow_arrows(surface: &Surface, spacing: f64, max_n: f64, min_slope: f64) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    if !(spacing > 0.0) {
        return out;
    }
    let b = surface.stats().bounds;
    let nx = ((b.max_x - b.min_x) / spacing).floor();
    let ny = ((b.max_y - b.min_y) / spacing).floor();
    if nx * ny > max_n {
        return flow_arrows(surface, spacing * ((nx * ny) / max_n).sqrt(), max_n, min_slope);
    }
    let (mut i, mut j0) = (0.0, 0.0);
    while i <= nx {
        j0 = 0.0;
        while j0 <= ny {
            let x = b.min_x + (i + 0.5) * spacing;
            let y = b.min_y + (j0 + 0.5) * spacing;
            if let Some(hit) = surface.locate(x - surface.ox, y - surface.oy, 1e-9) {
                let s = surface.slope_of(hit.t);
                if !(s.slope < min_slope) {
                    out.push(json!({ "x": jnum(x), "y": jnum(y), "ux": jnum(-s.gx / s.slope), "uy": jnum(-s.gy / s.slope), "slope": jnum(s.slope) }));
                }
            }
            j0 += 1.0;
        }
        i += 1.0;
    }
    let _ = j0;
    out
}

/// A pond of `ponding`.
#[derive(Clone, Debug)]
pub struct Pond {
    pub depth: f64,
    pub area: f64,
    pub volume: f64,
    pub spill: f64,
    pub x: f64,
    pub y: f64,
    pub verts: Vec<usize>,
}
/// `ponding(surface, { tol })`.
pub struct Ponding {
    pub ponds: Vec<Pond>,
    /// every vertex filled to the lowest level water can drain out at
    pub fill: Vec<f64>,
}

fn heap_push(heap: &mut Vec<(f64, usize)>, lv: f64, v: usize) {
    heap.push((lv, v));
    let mut i = heap.len() - 1;
    while i > 0 {
        let p = (i - 1) >> 1;
        if heap[p].0 <= heap[i].0 {
            break;
        }
        heap.swap(p, i);
        i = p;
    }
}
fn heap_pop(heap: &mut Vec<(f64, usize)>) -> Option<(f64, usize)> {
    let top = *heap.first()?;
    let last = heap.pop()?;
    if !heap.is_empty() {
        heap[0] = last;
        let mut i = 0;
        loop {
            let (l, r) = (2 * i + 1, 2 * i + 2);
            let mut m = i;
            if l < heap.len() && heap[l].0 < heap[m].0 {
                m = l;
            }
            if r < heap.len() && heap[r].0 < heap[m].0 {
                m = r;
            }
            if m == i {
                break;
            }
            heap.swap(m, i);
            i = m;
        }
    }
    Some(top)
}

/// `ponding(surface, { tol })`: every vertex filled to the lowest level water can drain out at (priority-flood from the surface's outer
/// edge, Barnes, Lehman & Mulla 2014); a pond is a connected group of vertices filled above their ground by more than `tol`.
pub fn ponding(surface: &Surface, tol: f64) -> Ponding {
    let n = surface.x.len();
    let (xs, ys, zs) = (&surface.x, &surface.y, &surface.z);
    let used = surface.used_vertices();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut order: Vec<u64> = Vec::new();
    let mut edge_count: HashMap<u64, u32> = HashMap::new();
    let nn = n as u64;
    let key = |a: usize, b: usize| if a < b { a as u64 * nn + b as u64 } else { b as u64 * nn + a as u64 };
    let tn = surface.tris.len();
    let mut k = 0;
    while k + 2 < tn {
        for e in 0..3 {
            let a = surface.tris.g(k + e) as usize;
            let b = surface.tris.g(k + (e + 1) % 3) as usize;
            if let Some(v) = adj.get_mut(a) {
                v.push(b);
            }
            let kk = key(a, b);
            let c = edge_count.entry(kk).or_insert(0);
            if *c == 0 {
                order.push(kk);
            }
            *c += 1;
        }
        k += 3;
    }
    let mut w = vec![f64::INFINITY; n];
    let mut done = vec![false; n];
    let mut heap: Vec<(f64, usize)> = Vec::new();
    for kk in &order {
        if edge_count.get(kk) == Some(&1) {
            let (a, b) = ((kk / nn) as usize, (kk % nn) as usize);
            for v in [a, b] {
                if !done[v] {
                    done[v] = true;
                    w[v] = zs.g(v);
                    heap_push(&mut heap, zs.g(v), v);
                }
            }
        }
    }
    while let Some((lv, v)) = heap_pop(&mut heap) {
        for &u in &adj[v] {
            if !done[u] && used.g(u) != 0 {
                done[u] = true;
                w[u] = max(zs.g(u), lv);
                heap_push(&mut heap, w[u], u);
            }
        }
    }
    let mut seen = vec![false; n];
    let mut ponds: Vec<Pond> = Vec::new();
    let wet = |v: usize| w[v] - zs.g(v) > tol;
    let tri_area =
        |a: usize, b: usize, c: usize| ((xs.g(b) - xs.g(a)) * (ys.g(c) - ys.g(a)) - (ys.g(b) - ys.g(a)) * (xs.g(c) - xs.g(a))).abs() / 2.0;
    for v in 0..n {
        if seen[v] || used.g(v) == 0 || !wet(v) {
            continue;
        }
        let mut verts: Vec<usize> = Vec::new();
        let mut stack = vec![v];
        seen[v] = true;
        while let Some(a) = stack.pop() {
            verts.push(a);
            for &u in &adj[a] {
                if !seen[u] && wet(u) {
                    seen[u] = true;
                    stack.push(u);
                }
            }
        }
        let set: HashSet<usize> = verts.iter().copied().collect();
        let (mut depth, mut area, mut volume, mut lx, mut ly) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for &a in &verts {
            depth = max(depth, w[a] - zs.g(a));
            lx += xs.g(a);
            ly += ys.g(a);
        }
        let mut k = 0;
        while k + 2 < tn {
            let (a, b, c) = (surface.tris.g(k) as usize, surface.tris.g(k + 1) as usize, surface.tris.g(k + 2) as usize);
            k += 3;
            if !set.contains(&a) && !set.contains(&b) && !set.contains(&c) {
                continue;
            }
            let ar = tri_area(a, b, c);
            let d = ((w[a] - zs.g(a)) + (w[b] - zs.g(b)) + (w[c] - zs.g(c))) / 3.0;
            if set.contains(&a) && set.contains(&b) && set.contains(&c) {
                area += ar;
                volume += ar * max(0.0, d);
            }
        }
        let len = verts.len() as f64;
        ponds.push(Pond { depth, area, volume, spill: w[verts[0]], x: lx / len + surface.ox, y: ly / len + surface.oy, verts });
    }
    ponds.sort_by(|a, b| {
        let c1 = b.volume - a.volume;
        js::ord(if c1 != 0.0 && !c1.is_nan() { c1 } else { b.depth - a.depth })
    });
    Ponding { ponds, fill: w }
}

/// Options of `gradeSceneItems`.
pub struct SceneOpts<'a> {
    pub unit_per_mm: f64,
    /// `slope: { limits }`
    pub slope: Option<&'a [f64]>,
    pub flow: bool,
}
impl Default for SceneOpts<'_> {
    fn default() -> Self {
        SceneOpts { unit_per_mm: 1.0, slope: None, flow: false }
    }
}

/// `gradeSceneItems(ls, surface, units, { unitPerMm, slope, flow, fixed })`: plan items (L-GRAD-*).
pub fn grade_scene_items(
    ls: Option<&Value>,
    surface: Option<&Surface>,
    units: &str,
    o: &SceneOpts,
    fixed: Option<&dyn Fn(f64) -> String>,
) -> Vec<Value> {
    let fx = |v: f64| match fixed {
        Some(f) => f(v),
        None => js::to_fixed(v, 2),
    };
    let mut items: Vec<Value> = Vec::new();
    let lab = 2;
    let u = o.unit_per_mm;
    for g in arr(ls.and_then(|l| l.get("grading"))) {
        if g.get("kind").and_then(Value::as_str) == Some("swale") {
            items.push(json!({ "layer": "L-GRAD-FLOW", "kind": "poly", "pts": g.get("pts"), "dashed": true }));
        } else {
            items.push(json!({ "layer": "L-GRAD-SPOT", "kind": "poly", "pts": g.get("pts"), "closed": true }));
        }
        if g.get("kind").and_then(Value::as_str) == Some("area") {
            for s in arr(g.get("spots")) {
                let (sx, sy, r) = (num(s.get("x")), num(s.get("y")), 0.8 * u);
                items.push(json!({ "layer": "L-GRAD-SPOT", "kind": "poly", "pts": [{ "x": jnum(sx - r), "y": jnum(sy - r) }, { "x": jnum(sx + r), "y": jnum(sy + r) }] }));
                items.push(json!({ "layer": "L-GRAD-SPOT", "kind": "poly", "pts": [{ "x": jnum(sx - r), "y": jnum(sy + r) }, { "x": jnum(sx + r), "y": jnum(sy - r) }] }));
                items.push(json!({ "layer": "L-GRAD-SPOT", "kind": "text", "x": jnum(sx + 1.2 * u), "y": jnum(sy + 1.2 * u), "mm": lab, "rot": 0, "text": format!("+{}", fx(num(s.get("z")))), "align": "left" }));
            }
            for c in arr(g.get("contours")) {
                items.push(json!({ "layer": "L-GRAD-SPOT", "kind": "poly", "pts": c.get("pts") }));
            }
        }
    }
    if let (Some(surf), Some(limits)) = (surface, o.slope) {
        let sc = slope_classes(surf, limits);
        for tr in arr(sc.get("tris")) {
            if tr.get("cls").and_then(Value::as_u64) == Some(limits.len() as u64) {
                items.push(json!({ "layer": "L-GRAD-SLOP", "kind": "poly", "pts": tr.get("pts"), "closed": true }));
            }
        }
    }
    if let (Some(surf), true) = (surface, o.flow) {
        let sp = 8.0 * u;
        for a in flow_arrows(surf, sp, 6000.0, 1e-4) {
            let (ax, ay, aux, auy) = (num(a.get("x")), num(a.get("y")), num(a.get("ux")), num(a.get("uy")));
            let l = sp * 0.35;
            let (x1, y1, x2, y2, h) = (ax - aux * l, ay - auy * l, ax + aux * l, ay + auy * l, l * 0.45);
            let p = |x: f64, y: f64| json!({ "x": jnum(x), "y": jnum(y) });
            items.push(json!({ "layer": "L-GRAD-FLOW", "kind": "poly", "pts": [p(x1, y1), p(x2, y2)] }));
            items.push(json!({ "layer": "L-GRAD-FLOW", "kind": "poly", "pts": [p(x2 - aux * h - auy * h * 0.6, y2 - auy * h + aux * h * 0.6), p(x2, y2), p(x2 - aux * h + auy * h * 0.6, y2 - auy * h - aux * h * 0.6)] }));
        }
        for p in ponding(surf, 1e-3).ponds.iter().take(200) {
            if p.depth < if units == "m" { 0.01 } else { 0.03 } {
                continue;
            }
            let r = max(1.5 * u, (p.area / std::f64::consts::PI).sqrt());
            items.push(json!({ "layer": "L-GRAD-FLOW", "kind": "arc", "c": { "x": jnum(p.x), "y": jnum(p.y) }, "r": jnum(r), "a0": 0, "a1": jnum(2.0 * std::f64::consts::PI) }));
            items.push(json!({ "layer": "L-GRAD-FLOW", "kind": "text", "x": jnum(p.x), "y": jnum(p.y), "mm": lab, "rot": 0, "text": t("ls.g.pond", &[("d", F::S(fx(p.depth)))]), "align": "center", "middle": true }));
        }
    }
    items
}
