//! powerline/landscape-obstacles.js (0.17.0): what the Landscape workspace puts above the ground, as obstacles under
//! overhead lines. They are worked out again from the landscape each time (never saved), so moving a tree or raising a
//! wall changes the checks at once.
//!
//! A plant is its canopy at mature spread (a 12-sided ring) and mature height; a hedge is its line at the tallest
//! species' height; a bed is its outline at the tallest species in its mix; a wall is its line at its top (the highest
//! station). The clearance is measured straight up from the top of the obstacle to the conductor where the span crosses
//! it in plan. The species index is a map from key to species (JSON, as landscape/planting.js builds it).

use std::collections::HashMap;

use serde_json::Value;

use crate::js::{self, fin};
use crate::landscape_irrigation::unit_m;

/// `LS_LIMIT`: obstacles from one landscape.
pub const LS_LIMIT: usize = 20000;

type Pt = (f64, f64);

/// `boxOf(pts)`: `(x0, y0, x1, y1)`.
pub fn box_of(pts: &[Pt]) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        x0 = js::min(x0, p.0);
        y0 = js::min(y0, p.1);
        x1 = js::max(x1, p.0);
        y1 = js::max(y1, p.1);
    }
    (x0, y0, x1, y1)
}
/// `ring(x, y, r, n)`: a closed ring of `n` sides (the first point repeated).
pub fn ring(x: f64, y: f64, r: f64, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|k| {
            let a = ((k % n) as f64) / (n as f64) * 2.0 * std::f64::consts::PI;
            (x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}
/// `mature(sp)`: the species' mature `(h, s)` when both are finite numbers.
pub fn mature(sp: Option<&Value>) -> Option<(f64, f64)> {
    let m = sp?.get("size")?.get("mature")?;
    Some((fin(m.get("h"))?, fin(m.get("s"))?))
}

fn pts_of(v: Option<&Value>) -> Vec<Pt> {
    js::arr(v).iter().filter_map(|q| Some((fin(q.get("x"))?, fin(q.get("y"))?))).collect()
}
fn pts_json(p: &[Pt]) -> Value {
    Value::Array(p.iter().map(|q| crate::jo! { "x" => q.0, "y" => q.1 }).collect())
}

/// Options of [`landscape_obstacles`].
#[derive(Default)]
pub struct Opts<'a> {
    /// key -> species
    pub index: Option<&'a HashMap<String, Value>>,
    pub units: &'a str,
    /// the power lines' rule set: `lsTrees` / `lsWalls` = the clearance rule for plants / walls, null = left out
    pub rules: Option<&'a Value>,
    pub ground_at: Option<&'a dyn Fn(f64, f64) -> Option<f64>>,
    /// landscape/hardscape.js `wallLayout` bound to the surface: wall -> `{ stations: [{ x, y, ground, top }] }`
    pub wall_layout: Option<&'a dyn Fn(&Value) -> Value>,
    /// species -> the name shown in the checks (default: the English common name, else the botanical)
    pub name_of: Option<&'a dyn Fn(&Value) -> String>,
}

/// `landscapeObstacles(ls, opts)`: `[{ id: 'ls:<kind>:<id>', kind, name, pts, h, ground, top, clearance, source, box }]`.
pub fn landscape_obstacles(ls: &Value, o: &Opts) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    if !ls.is_object() {
        return out;
    }
    let empty = HashMap::new();
    let idx = o.index.unwrap_or(&empty);
    let sp_of = |key: Option<&Value>| -> Option<&Value> { key.and_then(Value::as_str).and_then(|k| idx.get(k)) };
    let label = |sp: Option<&Value>| -> String {
        let t = match (o.name_of, sp) {
            (Some(f), Some(s)) => f(s),
            _ => {
                let en = sp.and_then(|s| s.get("names")).and_then(|n| n.get("en"));
                let v = if js::truthy(en) { en } else { sp.and_then(|s| s.get("botanical")) };
                if js::truthy(v) { js::string_or_empty(v) } else { String::new() }
            }
        };
        if !t.is_empty() { t } else { js::string_or_empty(sp.and_then(|s| s.get("key"))) }
    };
    let per_m = 1.0 / unit_m(o.units);
    let g = |x: f64, y: f64| -> Option<f64> { o.ground_at.and_then(|f| f(x, y)).filter(|z| z.is_finite()) };
    let trees = o.rules.and_then(|r| r.get("lsTrees")).filter(|v| !v.is_null());
    let walls = o.rules.and_then(|r| r.get("lsWalls")).filter(|v| !v.is_null());
    let push = |out: &mut Vec<Value>,
                id: String,
                kind: &str,
                name: String,
                pts: Vec<Pt>,
                h: f64,
                ground: Option<f64>,
                top: Option<f64>,
                clearance: &Value| {
        if out.len() < LS_LIMIT && pts.len() >= 2 {
            let b = box_of(&pts);
            out.push(crate::jo! { "id" => id, "kind" => kind, "name" => name, "pts" => pts_json(&pts), "h" => h, "ground" => ground, "top" => top, "clearance" => clearance.clone(),
                "source" => "landscape", "box" => crate::jo! { "x0" => b.0, "y0" => b.1, "x1" => b.2, "y1" => b.3 } });
        }
    };
    if let Some(tr) = trees.filter(|t| js::truthy(Some(t))) {
        for p in js::arr(ls.get("plants")) {
            let sp = sp_of(p.get("key"));
            let (Some(m), Some(x), Some(y)) = (mature(sp), fin(p.get("x")), fin(p.get("y"))) else { continue };
            let ground = fin(p.get("z")).or_else(|| g(x, y));
            push(
                &mut out,
                format!("ls:plant:{}", js::string_of(p.get("id"))),
                "plant",
                label(sp),
                ring(x, y, js::max(m.1 * per_m / 2.0, 0.1), 12),
                m.0 * per_m,
                ground,
                None,
                tr,
            );
        }
        for hd in js::arr(ls.get("hedges")) {
            let m = mature(sp_of(hd.get("key")));
            let pts = pts_of(hd.get("pts"));
            let Some(m) = m.filter(|_| pts.len() >= 2) else { continue };
            let name = if js::truthy(hd.get("name")) { js::string_or_empty(hd.get("name")) } else { label(sp_of(hd.get("key"))) };
            push(&mut out, format!("ls:hedge:{}", js::string_of(hd.get("id"))), "hedge", name, pts, m.0 * per_m, None, None, tr);
        }
        for b in js::arr(ls.get("beds")) {
            let pts = pts_of(b.get("pts"));
            let mut h = 0.0;
            for x in js::arr(b.get("mix")) {
                h = js::max(h, mature(sp_of(x.get("key"))).map_or(0.0, |m| m.0));
            }
            if pts.len() < 3 || !(h > 0.0) {
                continue;
            }
            let mut ring_pts = pts.clone();
            ring_pts.push(pts[0]);
            push(
                &mut out,
                format!("ls:bed:{}", js::string_of(b.get("id"))),
                "bed",
                js::string_or_empty(b.get("name")),
                ring_pts,
                h * per_m,
                None,
                None,
                tr,
            );
        }
    }
    if let Some(wl) = walls.filter(|t| js::truthy(Some(t))) {
        for w in js::arr(ls.get("hardscape")) {
            if w.get("kind").and_then(Value::as_str) != Some("wall") {
                continue;
            }
            let pts = pts_of(w.get("pts"));
            if pts.len() < 2 {
                continue;
            }
            let mut top: Option<f64> = None;
            if let Some(f) = o.wall_layout {
                let lay = f(w);
                for st in js::arr(lay.get("stations")) {
                    if let Some(t) = fin(st.get("top")) {
                        top = Some(top.map_or(t, |c| js::max(c, t)));
                    }
                }
            }
            if top.is_none() {
                top = fin(w.get("top"));
            }
            let h = fin(w.get("height")).unwrap_or(0.0);
            push(
                &mut out,
                format!("ls:wall:{}", js::string_of(w.get("id"))),
                "wall",
                js::string_or_empty(w.get("name")),
                pts,
                h,
                None,
                top,
                wl,
            );
        }
    }
    out
}
