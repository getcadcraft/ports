//! cellgrid.js (0.17.0): the Cell grid feature's data and its lattice maths, DOM-free: the tables and defaults, the refusals of its numbers, the
//! lattice (pitch, reach, area, a cell's outline and walls, the gap between two cells), the file reader, the "uses" predicates, and the pure
//! 2-D helpers of the random and Voronoi layouts (seeded generator, dart throwing, Voronoi cells, pointed tops). The solid is cellgrid-mesh.js.
//! The reader gives the key of the JS's refusal text (`t(key, { name })`) as its `Err`. `registerParamField` (the Properties list) is not ported.

use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const CELL_SHAPES: [&str; 5] = ["circle", "square", "hexagon", "slot", "teardrop"];
pub const CELL_LAYOUTS: [&str; 4] = ["straight", "staggered", "random", "voronoi"];
pub const CELL_EDGES: [&str; 2] = ["whole", "clip"];
pub const CELL_ENDS: [&str; 2] = ["through", "depth"];
pub const CELL_SIDES: [&str; 3] = ["in", "out", "both"];
pub const MAX_CELLS: f64 = 5000.0;
const SQ3: f64 = 1.732_050_807_568_877_2;

/// `CELLGRID_MORE()`.
pub fn cellgrid_more() -> Value {
    json!({"tip": 90, "point": 90, "seed": 1, "round": 0, "pointed": false, "overhang": 45, "fromAngle": 0, "toAngle": 360, "fromH": 0, "toH": 0})
}
/// `CELLGRID_DEFAULTS.cellgrid()`.
pub fn cellgrid_defaults() -> Value {
    let mut o = json!({"sketch": null, "faces": [], "shape": "hexagon", "size": 6, "slotLength": 12, "wall": 1.5, "margin": 2, "layout": "staggered", "angle": 0,
        "at": [0, 0], "edge": "whole", "end": "through", "depth": 1, "side": "in"});
    if let (Some(a), Some(m)) = (o.as_object_mut(), cellgrid_more().as_object()) {
        for (k, v) in m {
            a.insert(k.clone(), v.clone());
        }
    }
    o
}
/// `PERFORATE_DEFAULTS()`.
pub fn perforate_defaults() -> Value {
    json!({"sheet": true, "shape": "circle", "size": 5, "pitch": 8, "wall": 3, "margin": 5, "layout": "staggered", "end": "through", "side": "in"})
}

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    jv::s(v, k)
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
/// `f[k] ?? d` as a number.
fn nz(v: &Value, k: &str, d: f64) -> f64 {
    match v.get(k) {
        None | Some(Value::Null) => d,
        x => jv::as_num(x).unwrap_or(f64::NAN),
    }
}
fn gt0(v: &Value, k: &str) -> bool {
    n(v, k) > 0.0
}

/// `hasCounts(f)`.
pub fn has_counts(f: &Value) -> bool {
    (gt0(f, "perRow") || gt0(f, "rowCount")) && s(f, "layout") != "random" && s(f, "layout") != "voronoi"
}
/// `countsLayout(f)`.
pub fn counts_layout(f: &Value) -> bool {
    s(f, "layout") == "straight" || s(f, "layout") == "staggered"
}
/// `wallOf(f)`: the material between two cells, typed, or what the pitch leaves.
pub fn wall_of(f: &Value) -> f64 {
    if f.get("pitch").is_none() { n(f, "wall") } else { n(f, "pitch") - n(f, "size") }
}
fn fin(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
fn fin_n(x: f64, lo: f64, hi: f64) -> bool {
    x.is_finite() && x >= lo && x <= hi
}
fn pair(key: &str, vals: Option<Value>) -> Option<Value> {
    Some(match vals {
        Some(v) => json!([key, v]),
        None => json!([key]),
    })
}

/// `cellgridProblem(f)`: `[message key, values]` for the one thing wrong with the numbers and choices, else none.
pub fn cellgrid_problem(f: &Value) -> Option<Value> {
    let shape = s(f, "shape");
    if !CELL_SHAPES.contains(&shape) {
        return pair("cellgrid.err.shape", None);
    }
    if !fin(f.get("size"), 1e-6, 1e5) {
        return pair("cellgrid.err.positive", None);
    }
    if f.get("pitch").is_none() {
        if !fin(f.get("wall"), 1e-6, 1e5) {
            return pair("cellgrid.err.positive", None);
        }
    } else if !(fin(f.get("pitch"), 1e-6, 2e5) && fin_n(n(f, "pitch") - n(f, "size"), 1e-6, 1e5)) {
        return pair("cellgrid.err.pitch", Some(json!({"size": nv(js::prec_num(n(f, "size"), 6))})));
    }
    if shape == "slot" && !fin(f.get("slotLength"), 1e-6, 1e5) {
        return pair("cellgrid.err.positive", None);
    }
    if s(f, "layout") == "random" && shape == "slot" {
        return pair("cellgrid.err.slot_random", None);
    }
    let dv = |k: &str, d: f64| -> Value { f.get(k).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json!(d)) };
    if !fin(Some(&dv("tip", 90.0)), 60.0, 120.0) {
        return pair("cellgrid.err.tip", None);
    }
    if !fin(Some(&dv("point", 90.0)), -3600.0, 3600.0) {
        return pair("cellgrid.err.angle", None);
    }
    let seed = nz(f, "seed", 1.0);
    if !(js::is_integer(seed) && n(f, "seed") >= 0.0 && n(f, "seed") <= 2147483647.0) {
        return pair("cellgrid.err.seed", None);
    }
    if !fin(Some(&dv("round", 0.0)), 0.0, 1e5) {
        return pair("cellgrid.err.margin_neg", None);
    }
    if !fin(Some(&dv("overhang", 45.0)), 10.0, 85.0) {
        return pair("cellgrid.err.overhang", None);
    }
    if !(fin(Some(&dv("fromAngle", 0.0)), -3600.0, 3600.0)
        && fin(Some(&dv("toAngle", 360.0)), -3600.0, 3600.0)
        && nz(f, "toAngle", 360.0) > nz(f, "fromAngle", 0.0))
    {
        return pair("cellgrid.err.band_angle", None);
    }
    if !(fin(Some(&dv("fromH", 0.0)), 0.0, 1e9)
        && fin(Some(&dv("toH", 0.0)), 0.0, 1e9)
        && (nz(f, "toH", 0.0) == 0.0 || n(f, "toH") > nz(f, "fromH", 0.0)))
    {
        return pair("cellgrid.err.band_height", None);
    }
    if shape == "slot" && n(f, "slotLength") < n(f, "size") {
        return pair("cellgrid.err.slot_length", Some(json!({"min": nv(js::prec_num(n(f, "size"), 6))})));
    }
    if !fin(f.get("margin"), 0.0, 1e5) {
        return pair("cellgrid.err.margin_neg", None);
    }
    if !CELL_LAYOUTS.contains(&s(f, "layout")) {
        return pair("cellgrid.err.layout", None);
    }
    for k in ["perRow", "rowCount"] {
        if f.get(k).is_some() {
            let x = n(f, k);
            if !(js::is_integer(x) && x >= 0.0 && x <= MAX_CELLS) {
                return pair("cellgrid.err.count", Some(json!({"max": MAX_CELLS})));
            }
        }
    }
    if f.get("rowPitch").is_some() && !fin(f.get("rowPitch"), 0.0, 2e5) {
        return pair("cellgrid.err.row_pitch", None);
    }
    if (gt0(f, "perRow") || gt0(f, "rowCount") || gt0(f, "rowPitch")) && !counts_layout(f) {
        return pair("cellgrid.err.count_layout", None);
    }
    if !CELL_EDGES.contains(&s(f, "edge")) {
        return pair("cellgrid.err.edge", None);
    }
    if !CELL_ENDS.contains(&s(f, "end")) {
        return pair("cellgrid.err.end", None);
    }
    if !CELL_SIDES.contains(&s(f, "side")) {
        return pair("cellgrid.err.side", None);
    }
    if jv::truthy(f.get("sheet")) && s(f, "end") != "through" {
        return pair("cellgrid.err.sheet_through", None);
    }
    if s(f, "end") == "depth" && !fin(f.get("depth"), 1e-6, 1e5) {
        return pair("cellgrid.err.positive", None);
    }
    if !fin(Some(&dv("angle", 0.0)), -3600.0, 3600.0) {
        return pair("cellgrid.err.angle", None);
    }
    let at = jv::as_arr(f.get("at"));
    if !at.is_some_and(|a| a.len() == 2 && a.iter().all(|v| fin(Some(v), -1e9, 1e9))) {
        return pair("cellgrid.err.at", None);
    }
    None
}

/// `isStaggered(f)`.
pub fn is_staggered(f: &Value) -> bool {
    s(f, "shape") == "hexagon" || s(f, "layout") == "staggered"
}

/// `pitchOf(f)`: `{ pu, pv, off }`.
pub fn pitch_of(f: &Value) -> Value {
    let wall = wall_of(f);
    let p = if f.get("pitch").is_none() { n(f, "size") + n(f, "wall") } else { n(f, "pitch") };
    let shape = s(f, "shape");
    let o = |pu: f64, pv: f64, off: f64| json!({"pu": nv(pu), "pv": nv(pv), "off": nv(off)});
    if shape == "teardrop" {
        let q = p + (cell_reach(f) - n(f, "size") / 2.0);
        return if is_staggered(f) { o(q, q * SQ3 / 2.0, q / 2.0) } else { o(q, q, 0.0) };
    }
    if shape == "slot" {
        let pu = n(f, "slotLength") + wall;
        return o(pu, p, if is_staggered(f) { pu / 2.0 } else { 0.0 });
    }
    if shape == "hexagon" || (shape == "circle" && is_staggered(f)) {
        return o(p, p * SQ3 / 2.0, p / 2.0);
    }
    o(p, p, if is_staggered(f) { p / 2.0 } else { 0.0 })
}

/// `cellReach(f)`.
pub fn cell_reach(f: &Value) -> f64 {
    let size = n(f, "size");
    match s(f, "shape") {
        "circle" => size / 2.0,
        "square" => size * std::f64::consts::FRAC_1_SQRT_2,
        "hexagon" => size / SQ3,
        "teardrop" => size / 2.0 / js::sin(nz(f, "tip", 90.0) * std::f64::consts::PI / 360.0),
        _ => n(f, "slotLength") / 2.0,
    }
}

/// `cellArea(f)`.
pub fn cell_area(f: &Value) -> f64 {
    let sz = n(f, "size");
    match s(f, "shape") {
        "circle" => std::f64::consts::PI * sz * sz / 4.0,
        "square" => sz * sz,
        "hexagon" => SQ3 / 2.0 * sz * sz,
        "teardrop" => {
            let r = sz / 2.0;
            let d = cell_reach(f);
            let phi = js::acos(r / d);
            r * r * (std::f64::consts::PI - phi) + r * js::sqrt(d * d - r * r)
        }
        _ => sz * (n(f, "slotLength") - sz) + std::f64::consts::PI * sz * sz / 4.0,
    }
}

fn p2(p: [f64; 2]) -> Value {
    json!([nv(p[0]), nv(p[1])])
}

/// `cellShape(f, n)`: a whole cell about its own centre as `(poly, walls)`; a wall is `{ seg: [a, b] }` or `{ cyl: [cx, cy], r, arc? }`.
pub fn cell_shape(f: &Value, nfac: f64) -> (Vec<[f64; 2]>, Vec<Value>) {
    let sz = n(f, "size");
    let mut poly: Vec<[f64; 2]> = Vec::new();
    let mut walls: Vec<Value> = Vec::new();
    match s(f, "shape") {
        "square" => {
            let h = sz / 2.0;
            poly.extend([[-h, -h], [h, -h], [h, h], [-h, h]]);
        }
        "hexagon" => {
            let r = sz / SQ3;
            for k in 0..6 {
                let a = std::f64::consts::PI / 6.0 + f64::from(k) * std::f64::consts::PI / 3.0;
                poly.push([r * js::cos(a), r * js::sin(a)]);
            }
        }
        "teardrop" => {
            let r = sz / 2.0;
            let d = cell_reach(f);
            let phi = js::acos(r / d);
            let th = nz(f, "point", 90.0) * std::f64::consts::PI / 180.0;
            let m = js::max(8.0, js::round(nfac));
            let span = 2.0 * std::f64::consts::PI - 2.0 * phi;
            let k = js::max(4.0, (m * span / (2.0 * std::f64::consts::PI)).ceil());
            poly.push([d * js::cos(th), d * js::sin(th)]);
            let mut q = 0.0;
            while q <= k && poly.len() < 1_000_000 {
                let a = th + phi + span * q / k;
                poly.push([r * js::cos(a), r * js::sin(a)]);
                q += 1.0;
            }
            let (p0, p1, pl) = (poly[0], poly[1], poly[poly.len() - 1]);
            walls.push(json!({"seg": [p2(p0), p2(p1)]}));
            walls.push(json!({"cyl": [0, 0], "r": nv(r), "arc": [nv(th + phi), nv(th + phi + span)]}));
            walls.push(json!({"seg": [p2(pl), p2(p0)]}));
            return (poly, walls);
        }
        "circle" => {
            let r = sz / 2.0;
            let m = js::max(8.0, js::round(nfac));
            let mut k = 0.0;
            while k < m && poly.len() < 1_000_000 {
                let a = 2.0 * std::f64::consts::PI * k / m;
                poly.push([r * js::cos(a), r * js::sin(a)]);
                k += 1.0;
            }
            walls.push(json!({"cyl": [0, 0], "r": nv(r)}));
            return (poly, walls);
        }
        _ => {
            let r = sz / 2.0;
            let l = n(f, "slotLength") / 2.0 - r;
            let m = js::max(4.0, js::round(nfac / 2.0));
            let mut k = 0.0;
            while k <= m && poly.len() < 1_000_000 {
                let a = -std::f64::consts::PI / 2.0 + std::f64::consts::PI * k / m;
                poly.push([l + r * js::cos(a), r * js::sin(a)]);
                k += 1.0;
            }
            k = 0.0;
            while k <= m && poly.len() < 2_000_000 {
                let a = std::f64::consts::PI / 2.0 + std::f64::consts::PI * k / m;
                poly.push([-l + r * js::cos(a), r * js::sin(a)]);
                k += 1.0;
            }
            walls.push(json!({"seg": [p2([-l, -r]), p2([l, -r])]}));
            walls.push(json!({"cyl": [nv(l), 0], "r": nv(r), "arc": [nv(-std::f64::consts::PI / 2.0), nv(std::f64::consts::PI / 2.0)]}));
            walls.push(json!({"seg": [p2([l, r]), p2([-l, r])]}));
            walls.push(json!({"cyl": [nv(-l), 0], "r": nv(r), "arc": [nv(std::f64::consts::PI / 2.0), nv(1.5 * std::f64::consts::PI)]}));
            return (poly, walls);
        }
    }
    for k in 0..poly.len() {
        walls.push(json!({"seg": [p2(poly[k]), p2(poly[(k + 1) % poly.len()])]}));
    }
    (poly, walls)
}

/// `cellGap(f, dx, dy, n = 64)`: the material between a cell and the same cell moved by (dx, dy): 0 when they touch or overlap.
pub fn cell_gap(f: &Value, dx: f64, dy: f64, nfac: f64) -> f64 {
    if s(f, "shape") == "circle" {
        return js::max(0.0, js::hypot2(dx, dy) - n(f, "size"));
    }
    let a = cell_shape(f, nfac).0;
    let b: Vec<[f64; 2]> = a.iter().map(|p| [p[0] + dx, p[1] + dy]).collect();
    let apart = |p: &[[f64; 2]], q: &[[f64; 2]]| {
        (0..p.len()).any(|i| {
            let (st, e) = (p[i], p[(i + 1) % p.len()]);
            let (nx, ny) = (e[1] - st[1], st[0] - e[0]);
            q.iter().all(|&[x, y]| (x - st[0]) * nx + (y - st[1]) * ny > 1e-12)
        })
    };
    if !apart(&a, &b) && !apart(&b, &a) {
        return 0.0;
    }
    let mut d = f64::INFINITY;
    for (p, q) in [(&a, &b), (&b, &a)] {
        for &[px, py] in p.iter() {
            for i in 0..q.len() {
                let (st, e) = (q[i], q[(i + 1) % q.len()]);
                let (vx, vy) = (e[0] - st[0], e[1] - st[1]);
                let l2 = vx * vx + vy * vy;
                let k = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((px - st[0]) * vx + (py - st[1]) * vy) / l2)) } else { 0.0 };
                d = js::min(d, js::hypot2(px - st[0] - k * vx, py - st[1] - k * vy));
            }
        }
    }
    d
}

/// `facetArea(f, n = 64)`.
pub fn facet_area(f: &Value, nfac: f64) -> f64 {
    let (poly, _) = cell_shape(f, nfac);
    let mut a = 0.0;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    js::abs(a) / 2.0
}

/// What `readCellgrid` needs of part.js's reader context `c`.
pub struct ReadCtx<'a> {
    pub ids: &'a dyn Fn(&str) -> bool,
    pub good_name: &'a dyn Fn(&Value) -> bool,
    pub name_features: &'a dyn Fn(&Value) -> Vec<String>,
}

/// `readCellgrid(f, g, c)`: fills `g` (which carries its `name`); `Err` is the catalog key of the JS's refusal text.
pub fn read_cellgrid(f: &Value, g: &mut Value, c: &ReadCtx) -> Result<(), &'static str> {
    let need = |ok: bool, key: &'static str| if ok { Ok(()) } else { Err(key) };
    let sketch = f.get("sketch");
    need(jv::nullish(sketch) || sketch.and_then(Value::as_str).is_some_and(|x| (c.ids)(x)), "cellgrid.file.bad.source")?;
    let faces = jv::as_arr(f.get("faces"));
    need(faces.is_some_and(|a| a.len() <= 1), "cellgrid.file.bad.source")?;
    let mut out = Vec::new();
    for r in faces.map_or(&[][..], Vec::as_slice) {
        let name = r.get("name").cloned().unwrap_or(Value::Null);
        need(
            jv::is_obj_like(Some(r)) && (c.good_name)(&name) && (c.name_features)(&name).iter().all(|x| (c.ids)(x)),
            "model.file.bad.a_face_reference",
        )?;
        let at = r.get("at");
        let at_ok = match at {
            None => true,
            Some(Value::Array(a)) => {
                a.len() == 3 && a.iter().all(|x| jv::as_num(Some(x)).is_some_and(|v| v.is_finite() && js::abs(v) <= 1e9))
            }
            _ => false,
        };
        need(at_ok, "model.file.bad.a_face_position")?;
        let mut o = json!({"name": name});
        if let Some(a @ Value::Array(_)) = at {
            if jv::truthy(Some(a)) {
                jv::set(&mut o, "at", a.clone());
            }
        }
        out.push(o);
    }
    jv::set(g, "faces", Value::Array(out.clone()));
    need(usize::from(jv::truthy(f.get("sketch"))) + out.len() == 1, "cellgrid.file.bad.source")?;
    let get = |k: &str| f.get(k).cloned();
    let or = |k: &str, d: Value| match f.get(k) {
        None | Some(Value::Null) => d,
        Some(v) => v.clone(),
    };
    jv::set(g, "sketch", or("sketch", Value::Null));
    for (k, d) in [("slotLength", json!(12)), ("angle", json!(0)), ("depth", json!(1))] {
        jv::set(g, k, or(k, d));
    }
    for k in ["shape", "size", "wall", "margin", "layout", "edge", "end", "side"] {
        match get(k) {
            Some(v) => jv::set(g, k, v),
            None => jv::del(g, k),
        }
    }
    match f.get("at") {
        Some(v) => jv::set(g, "at", v.clone()),
        None => jv::del(g, "at"),
    }
    if let Some(p) = f.get("pitch") {
        jv::set(g, "pitch", p.clone());
    }
    for k in ["perRow", "rowCount"] {
        if f.get(k).is_some() {
            let x = n(f, k);
            need(js::is_integer(x) && x >= 0.0 && x <= MAX_CELLS, "cellgrid.file.bad.size")?;
            if x > 0.0 {
                jv::set(g, k, nv(x));
            }
        }
    }
    if f.get("rowPitch").is_some() {
        let x = n(f, "rowPitch");
        need(f.get("rowPitch").is_some_and(Value::is_number) && x >= 0.0 && x <= 2e5, "cellgrid.file.bad.size")?;
        if x > 0.0 {
            jv::set(g, "rowPitch", nv(x));
        }
    }
    if let Some(v) = f.get("onWall") {
        need(v.is_boolean(), "cellgrid.file.bad.size")?;
        if jv::is_true(Some(v)) {
            jv::set(g, "onWall", json!(true));
        }
    }
    let more = cellgrid_more();
    if let Some(m) = more.as_object() {
        for (k, d) in m {
            match f.get(k) {
                Some(v) => {
                    let same = (v.is_number() && d.is_number()) || (v.is_boolean() && d.is_boolean());
                    need(same, "cellgrid.file.bad.size")?;
                    jv::set(g, k, v.clone());
                }
                None => jv::set(g, k, d.clone()),
            }
        }
    }
    if let Some(v) = f.get("sheet") {
        need(v.is_boolean(), "cellgrid.file.bad.size")?;
        if jv::is_true(Some(v)) {
            jv::set(g, "sheet", json!(true));
        }
    }
    need(cellgrid_problem(g).is_none(), "cellgrid.file.bad.size")
}

fn cellgrids(part: &Value) -> impl Iterator<Item = &Value> {
    jv::arr(part.get("features")).iter().filter(|f| s(f, "type") == "cellgrid")
}
/// `usesCellgridCounts(part)`.
pub fn uses_cellgrid_counts(part: &Value) -> bool {
    cellgrids(part).any(|f| gt0(f, "perRow") || gt0(f, "rowCount"))
}
/// `usesCellgridWall(part)`.
pub fn uses_cellgrid_wall(part: &Value) -> bool {
    cellgrids(part).any(|f| {
        gt0(f, "rowPitch")
            || (jv::is_true(f.get("onWall")) && !jv::arr(f.get("faces")).is_empty() && (gt0(f, "perRow") || gt0(f, "rowCount")))
    })
}
/// `usesCellgrid(part)`.
pub fn uses_cellgrid(part: &Value) -> bool {
    cellgrids(part).next().is_some()
}
/// `usesPerforate(part)`.
pub fn uses_perforate(part: &Value) -> bool {
    cellgrids(part).any(|f| f.get("pitch").is_some() || jv::is_true(f.get("sheet")))
}
/// `usesCellgridMore(part)`.
pub fn uses_cellgrid_more(part: &Value) -> bool {
    cellgrids(part).any(|f| {
        s(f, "shape") == "teardrop"
            || s(f, "layout") == "random"
            || s(f, "layout") == "voronoi"
            || jv::is_true(f.get("pointed"))
            || nz(f, "fromAngle", 0.0) != 0.0
            || nz(f, "toAngle", 360.0) != 360.0
            || nz(f, "fromH", 0.0) != 0.0
            || nz(f, "toH", 0.0) != 0.0
    })
}

/// `ToUint32` of a number.
fn to_u32(x: f64) -> u32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4294967296.0)) as u32
}
/// `rng(seed)`: a mulberry32 generator, the same numbers on every machine. Call the closure for a number in [0, 1).
pub fn rng(seed: f64) -> impl FnMut() -> f64 {
    let mut st: u32 = to_u32(seed).wrapping_add(0x9E37_79B9);
    move || {
        st = st.wrapping_add(0x6D2B_79F5);
        let mut z = st;
        z = (z ^ (z >> 15)).wrapping_mul(z | 1);
        z ^= z.wrapping_add((z ^ (z >> 7)).wrapping_mul(z | 61));
        f64::from(z ^ (z >> 14)) / 4294967296.0
    }
}

/// `poissonPoints({ seed, box, D, accept, max, tries })`: dart throwing, the points in the order they were found.
pub fn poisson_points(
    seed: f64,
    bx: [f64; 4],
    d: f64,
    accept: &dyn Fn([f64; 2]) -> bool,
    max: Option<f64>,
    tries: Option<f64>,
) -> Vec<[f64; 2]> {
    let [x0, x1, y0, y1] = bx;
    let max = max.unwrap_or(MAX_CELLS);
    let mut rand = rng(seed);
    let g = d / std::f64::consts::SQRT_2;
    let nx = js::max(1.0, ((x1 - x0) / g).ceil());
    let ny = js::max(1.0, ((y1 - y0) / g).ceil());
    let cell_of = |x: f64, y: f64| -> i64 {
        let cx = js::min(nx - 1.0, js::max(0.0, ((x - x0) / g).floor()));
        let cy = js::min(ny - 1.0, js::max(0.0, ((y - y0) / g).floor()));
        (cx + nx * cy) as i64
    };
    let mut grid: HashMap<i64, [f64; 2]> = HashMap::new();
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let n_try = tries.unwrap_or_else(|| js::min(400000.0, 3000.0 + (60.0 * (x1 - x0) * (y1 - y0) / (d * d)).ceil()));
    let d2 = d * d * (1.0 - 1e-12);
    let mut a = 0.0;
    while a < n_try && (pts.len() as f64) <= max {
        a += 1.0;
        let x = x0 + rand() * (x1 - x0);
        let y = y0 + rand() * (y1 - y0);
        let cx = js::min(nx - 1.0, js::max(0.0, ((x - x0) / g).floor()));
        let cy = js::min(ny - 1.0, js::max(0.0, ((y - y0) / g).floor()));
        let mut clash = false;
        let mut j = js::max(0.0, cy - 2.0);
        while j <= js::min(ny - 1.0, cy + 2.0) && !clash {
            let mut i = js::max(0.0, cx - 2.0);
            while i <= js::min(nx - 1.0, cx + 2.0) {
                if let Some(q) = grid.get(&((i + nx * j) as i64)) {
                    if (q[0] - x).powi(2) + (q[1] - y).powi(2) < d2 {
                        clash = true;
                        break;
                    }
                }
                i += 1.0;
            }
            j += 1.0;
        }
        if clash || !accept([x, y]) {
            continue;
        }
        grid.insert(cell_of(x, y), [x, y]);
        pts.push([x, y]);
    }
    pts
}

/// `clipHalf(poly, a, b, c)`: a convex polygon kept on the side of the line where a*x + b*y <= c.
pub fn clip_half(poly: &[[f64; 2]], a: f64, b: f64, c: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let dp = a * p[0] + b * p[1] - c;
        let dq = a * q[0] + b * q[1] - c;
        if dp <= 0.0 {
            out.push(p);
        }
        if (dp < 0.0 && dq > 0.0) || (dp > 0.0 && dq < 0.0) {
            let t = dp / (dp - dq);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    out
}

/// `voronoiPolys(seeds, D)`: the Voronoi cell of every seed (convex, counter-clockwise), bounded by a box of half-size 2.5 D about the seed.
pub fn voronoi_polys(seeds: &[[f64; 2]], d: f64) -> Vec<Vec<[f64; 2]>> {
    let r = 7.2 * d;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let cell = |x: f64| (x / d).floor() as i64;
    for (n, s) in seeds.iter().enumerate() {
        grid.entry((cell(s[0]), cell(s[1]))).or_default().push(n);
    }
    let reach = (r / d).ceil() as i64;
    seeds
        .iter()
        .enumerate()
        .map(|(n, s)| {
            let h = 2.5 * d;
            let mut poly = vec![[s[0] - h, s[1] - h], [s[0] + h, s[1] - h], [s[0] + h, s[1] + h], [s[0] - h, s[1] + h]];
            let mut near: Vec<(f64, usize)> = Vec::new();
            let (ci, cj) = (cell(s[0]), cell(s[1]));
            for i in (ci - reach)..=(ci + reach) {
                for j in (cj - reach)..=(cj + reach) {
                    for &m in grid.get(&(i, j)).map_or(&[][..], Vec::as_slice) {
                        if m == n {
                            continue;
                        }
                        let dd = js::hypot2(seeds[m][0] - s[0], seeds[m][1] - s[1]);
                        if dd <= r {
                            near.push((dd, m));
                        }
                    }
                }
            }
            near.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal).then(p.1.cmp(&q.1)));
            for (dd, m) in near {
                let mut far = 0.0;
                for v in &poly {
                    far = js::max(far, js::hypot2(v[0] - s[0], v[1] - s[1]));
                }
                if dd / 2.0 > far {
                    break;
                }
                let o = seeds[m];
                let (a, b) = (o[0] - s[0], o[1] - s[1]);
                poly = clip_half(&poly, a, b, (o[0] * o[0] + o[1] * o[1] - s[0] * s[0] - s[1] * s[1]) / 2.0);
                if poly.len() < 3 {
                    break;
                }
            }
            poly
        })
        .collect()
}

/// `pointedTop(poly, up, overhang)`: a convex cell polygon cut under two lines of slope `overhang` degrees meeting at its highest point.
pub fn pointed_top(poly: &[[f64; 2]], up: f64, overhang: f64) -> Vec<[f64; 2]> {
    let a = (90.0 - up) * std::f64::consts::PI / 180.0;
    let (ca, sa) = (js::cos(a), js::sin(a));
    let rot = |p: [f64; 2], s: f64| [p[0] * ca - s * p[1] * sa, s * p[0] * sa + p[1] * ca];
    let q: Vec<[f64; 2]> = poly.iter().map(|&p| rot(p, 1.0)).collect();
    let top = q.iter().fold(f64::NEG_INFINITY, |m, p| js::max(m, p[1]));
    let tol = 1e-9 * js::max(1.0, js::abs(top));
    let hi: Vec<&[f64; 2]> = q.iter().filter(|p| p[1] >= top - tol).collect();
    let qx = (hi.iter().fold(f64::INFINITY, |m, p| js::min(m, p[0])) + hi.iter().fold(f64::NEG_INFINITY, |m, p| js::max(m, p[0]))) / 2.0;
    let k = js::tan(overhang * std::f64::consts::PI / 180.0);
    let mut r = clip_half(&q, k, 1.0, top + k * qx);
    r = clip_half(&r, -k, 1.0, top - k * qx);
    r.iter().map(|p| [p[0] * ca + p[1] * sa, -p[0] * sa + p[1] * ca]).collect()
}
