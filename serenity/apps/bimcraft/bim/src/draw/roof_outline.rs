//! roof-outline.js — MW.1654: the outline of a roof made from walls. It is the walls' outline under the roof's seed until the roof is
//! given its own (`CadCraft_Roof.Points`, plan mm of the walls' level, anticlockwise); then its edge settings are keyed by edge number
//! (`@i`) only. Pure: [`roof_outline`], [`is_own`], [`walls_outline`], [`edge_walls_for`], [`corner_map`], [`line_map`], [`reshape`],
//! [`back_to_walls`] (gutters and glazing are kept as the JSON the roof record holds them in).

use serde_json::{Map, Value as J};

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2, dist};
use crate::draw::roof::{EdgeSet, WallSeg, edge_walls_seg, format_edges, parse_edges};
use crate::draw::rooms::{AsLoop, label_point, loop_at};

/// A roof as these functions read it: `{ points?, seed, edges, gables, gutters?, glazing? }`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RoofIn {
    pub points: Option<Vec<V2>>,
    pub seed: V2,
    pub edges: String,
    pub gables: Vec<f64>,
    pub gutters: Option<J>,
    pub glazing: Option<J>,
}

/// A plan loop of `storeyLoops(...).outlines`: `{ poly, holes, area, perimeter }`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LoopOut {
    pub poly: Vec<V2>,
    pub holes: Vec<Vec<V2>>,
    pub area: f64,
    pub perimeter: f64,
}
impl AsLoop for LoopOut {
    fn poly(&self) -> &[V2] {
        &self.poly
    }
    fn holes(&self) -> &[Vec<V2>] {
        &self.holes
    }
    fn area(&self) -> f64 {
        self.area
    }
}

fn area2(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - a[1] * b[0];
    }
    s / 2.0
}

/// `isOwn(r)`
pub fn is_own(r: &RoofIn) -> bool {
    r.points.as_ref().is_some_and(|p| p.len() >= 3)
}

/// `roofOutline(r, L)`: the walls' outline under the seed, or the roof's own.
pub fn roof_outline(r: &RoofIn, outlines: &[LoopOut]) -> Option<LoopOut> {
    if !is_own(r) {
        return loop_at(outlines, r.seed).cloned();
    }
    let poly = r.points.clone().unwrap_or_default();
    let n = poly.len();
    let perimeter = (0..n).fold(0.0, |s, i| s + dist(poly[i], poly[(i + 1) % n]));
    Some(LoopOut { area: area2(&poly).abs(), perimeter, holes: Vec::new(), poly })
}

/// `wallsOutline(r, L)`: the walls' outline a roof with its own outline goes back to: under its seed, else under the middle of its own.
pub fn walls_outline(r: &RoofIn, outlines: &[LoopOut]) -> Option<LoopOut> {
    if let Some(l) = loop_at(outlines, r.seed) {
        return Some(l.clone());
    }
    if is_own(r) { loop_at(outlines, label_point(r.points.as_deref().unwrap_or(&[]))).cloned() } else { None }
}

/// `edgeWallsFor(r, walls)`: the walls that may key an edge (none for its own outline).
pub fn edge_walls_for<'a>(r: &RoofIn, walls: &'a [WallSeg]) -> &'a [WallSeg] {
    if is_own(r) { &[] } else { walls }
}

/// `cornerMap(prev, next)`: per new edge, the old edge whose settings it takes (a corner moved, added or removed).
pub fn corner_map(prev: &[V2], next: &[V2]) -> Vec<i64> {
    let n = next.len();
    if n == prev.len() {
        return (0..n as i64).collect();
    }
    let (longer, shorter) = if n > prev.len() { (next, prev) } else { (prev, next) };
    let mut j = 0usize;
    while j < shorter.len() && dist(longer[j], shorter[j]) < 0.5 {
        j += 1;
    }
    let j = j as i64;
    (0..n as i64)
        .map(|k| {
            if n > prev.len() {
                if k < j {
                    k
                } else if j == 0 {
                    if k == 0 { prev.len() as i64 - 1 } else { k - 1 }
                } else {
                    k - 1
                }
            } else if k < j - 1 || k == j - 1 || k < j {
                k
            } else {
                k + 1
            }
        })
        .collect()
}

/// `lineMap(prev, next)`: the old edge on the same line and facing the same way, else None.
pub fn line_map(prev: &[V2], next: &[V2]) -> Vec<Option<usize>> {
    let n = next.len();
    (0..n)
        .map(|i| {
            let (a, b) = (next[i], next[(i + 1) % n]);
            let l = dist(a, b);
            if l < 1.0 {
                return None;
            }
            let (mut best, mut most) = (None, 0.0);
            for j in 0..prev.len() {
                let (c, d) = (prev[j], prev[(j + 1) % prev.len()]);
                let mm = dist(c, d);
                if mm < 1.0 {
                    continue;
                }
                let u = [(d[0] - c[0]) / mm, (d[1] - c[1]) / mm];
                let off = |p: V2| (u[0] * (p[1] - c[1]) - u[1] * (p[0] - c[0])).abs();
                if off(a) > 5.0 || off(b) > 5.0 || u[0] * (b[0] - a[0]) + u[1] * (b[1] - a[1]) <= 0.0 {
                    continue;
                }
                let s = |p: V2| u[0] * (p[0] - c[0]) + u[1] * (p[1] - c[1]);
                let over = m::min(mm, s(b)) - m::max(0.0, s(a));
                if over >= m::min(l, mm) / 2.0 && over > most {
                    most = over;
                    best = Some(j);
                }
            }
            best
        })
        .collect()
}

/// Each old edge's own setting (or None), whatever it was keyed by.
fn per_edge(r: &RoofIn, walls: &[WallSeg], outline: &[V2]) -> Vec<Option<EdgeSet>> {
    let map = parse_edges(&r.edges);
    let guids = if is_own(r) { Vec::new() } else { edge_walls_seg(outline, walls) };
    (0..outline.len())
        .map(|i| {
            let key = guids.get(i).cloned().flatten().filter(|g| !g.is_empty()).unwrap_or_else(|| format!("@{i}"));
            if let Some((_, e)) = map.iter().find(|(k, _)| *k == key) {
                return Some(e.clone());
            }
            if r.gables.contains(&(i as f64)) && map.is_empty() {
                return Some(EdgeSet { kind: "gable".into(), pitch: None, overhang: None });
            }
            None
        })
        .collect()
}

fn edge_of(v: &J, key: &str) -> Option<f64> {
    v.get(key).and_then(J::as_f64)
}
fn num_json(x: f64) -> J {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9.0e15 {
        J::from(x as i64)
    } else {
        serde_json::Number::from_f64(x).map_or(J::Null, J::Number)
    }
}

/// Gutters (picked edges and outlets) and glazing (picked edges) name edges by number: carried to the new outline.
fn carried(r: &RoofIn, prev: &[V2], next: &[V2], map: &[Option<usize>]) -> (Option<J>, Option<J>) {
    let from = |old: usize| -> Vec<usize> { map.iter().enumerate().filter(|(_, j)| **j == Some(old)).map(|(i, _)| i).collect() };
    let edge_list = |list: &[f64]| -> Vec<usize> {
        map.iter().enumerate().filter(|(_, j)| j.is_some_and(|j| list.contains(&(j as f64)))).map(|(i, _)| i).collect()
    };
    let mut gutters = r.gutters.clone();
    let mut glazing = r.glazing.clone();
    if let Some(g) = &gutters {
        let mut outlets: Vec<J> = Vec::new();
        for o in g.get("outlets").and_then(J::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            let (Some(e), Some(t0)) = (edge_of(o, "edge"), edge_of(o, "t")) else { continue };
            if e.fract() != 0.0 || e < 0.0 || e >= prev.len() as f64 {
                continue;
            }
            let e = e as usize;
            let (a, b) = (prev[e], prev[(e + 1) % prev.len()]);
            let at = [a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0];
            let mut best: Option<(f64, usize, f64)> = None;
            for i in from(e) {
                let (c, d) = (next[i], next[(i + 1) % next.len()]);
                let l2 = dist(c, d).powi(2);
                let l2 = if l2 != 0.0 && !l2.is_nan() { l2 } else { 1.0 };
                let t = m::max(0.0, m::min(1.0, ((at[0] - c[0]) * (d[0] - c[0]) + (at[1] - c[1]) * (d[1] - c[1])) / l2));
                let far = dist(at, [c[0] + (d[0] - c[0]) * t, c[1] + (d[1] - c[1]) * t]);
                if best.is_none_or(|b| far < b.0) {
                    best = Some((far, i, m::round(t * 10000.0) / 10000.0));
                }
            }
            if let Some((_, edge, t)) = best {
                outlets.push(serde_json::json!({ "edge": edge, "t": num_json(t) }));
            }
        }
        let edges = match g.get("edges") {
            Some(J::Array(a)) => {
                J::Array(edge_list(&a.iter().filter_map(J::as_f64).collect::<Vec<_>>()).into_iter().map(J::from).collect())
            }
            _ => J::String("all".into()),
        };
        let mut o: Map<String, J> = g.as_object().cloned().unwrap_or_default();
        o.insert("edges".into(), edges);
        o.insert("outlets".into(), J::Array(outlets));
        gutters = Some(J::Object(o));
    }
    if let Some(g) = &glazing
        && let Some(J::Array(a)) = g.get("edges")
    {
        let edges = edge_list(&a.iter().filter_map(J::as_f64).collect::<Vec<_>>());
        glazing = if edges.is_empty() {
            None
        } else {
            let mut o: Map<String, J> = g.as_object().cloned().unwrap_or_default();
            o.insert("edges".into(), J::Array(edges.into_iter().map(J::from).collect()));
            Some(J::Object(o))
        };
    }
    (gutters, glazing)
}

/// What `reshape` answers: `{ points, edges, gutters, glazing }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Reshaped {
    pub points: Vec<V2>,
    pub edges: String,
    pub gutters: Option<J>,
    pub glazing: Option<J>,
}

/// `reshape(r, walls, prev, next, map)`: prev to next; `map[i]` = the old edge new edge i takes after. The result is anticlockwise.
pub fn reshape(r: &RoofIn, walls: &[WallSeg], prev: &[V2], next: &[V2], map: &[Option<usize>]) -> Reshaped {
    let old = per_edge(r, walls, prev);
    let mut points = next.to_vec();
    let mut mm = map.to_vec();
    if area2(&points) < 0.0 {
        let n = points.len();
        points.reverse();
        mm = (0..n).map(|k| map.get((((n as i64 - 2 - k as i64) % n as i64) + n as i64) as usize % n).copied().flatten()).collect();
    }
    let mut edges: Vec<(String, EdgeSet)> = Vec::new();
    for (i, j) in mm.iter().enumerate() {
        if let Some(e) = j.and_then(|j| old.get(j).cloned().flatten()) {
            edges.push((format!("@{i}"), e));
        }
    }
    let (gutters, glazing) = carried(r, prev, &points, &mm);
    Reshaped { points, edges: format_edges(&edges), gutters, glazing }
}

/// What `backToWalls` answers: `{ edges, lost, gutters, glazing }`.
#[derive(Clone, Debug, PartialEq)]
pub struct BackToWalls {
    pub edges: String,
    pub lost: usize,
    pub gutters: Option<J>,
    pub glazing: Option<J>,
}

/// `backToWalls(r, walls, outline)`: the roof's settings on the walls' outline again.
pub fn back_to_walls(r: &RoofIn, walls: &[WallSeg], outline: &LoopOut) -> R<BackToWalls> {
    let prev = r.points.clone().ok_or_else(|| JsErr("Cannot read properties of undefined (reading 'length')".into()))?;
    let map = line_map(&prev, &outline.poly);
    let old = per_edge(r, walls, &prev);
    let guids = edge_walls_seg(&outline.poly, walls);
    let mut edges: Vec<(String, EdgeSet)> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    for (i, j) in map.iter().enumerate() {
        let key = guids.get(i).cloned().flatten().filter(|g| !g.is_empty()).unwrap_or_else(|| format!("@{i}"));
        if let Some(j) = j
            && let Some(Some(e)) = old.get(*j)
            && !edges.iter().any(|(k, _)| *k == key)
        {
            edges.push((key, e.clone()));
            used.push(*j);
        }
    }
    let lost = old.iter().enumerate().filter(|(j, e)| e.is_some() && !used.contains(j)).count();
    let (gutters, glazing) = carried(r, &prev, &outline.poly, &map);
    Ok(BackToWalls { edges: format_edges(&edges), lost, gutters, glazing })
}
