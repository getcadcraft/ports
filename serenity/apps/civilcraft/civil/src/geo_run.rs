//! geo-run.js — the one place the junction, striping, turnout, clearance and investigation-plan calculations are run from a saved item
//! (0.8 EG.9/10/11/27/28 and CV.1), and the drawing of them as plan entities. Items are what geo-state.js keeps, in the PROJECT's length unit;
//! `units` is `m` or `ft` and every engine works in metres. Items and results are JSON (`serde_json::Value`).
//!
//! Ported here: `runJunction`, `runStripe`, `runTurnout`, `runClearance`, `planEntities`, `runDrawing` (with its layers). The ones that run
//! the soil, mining, telecom and network engines are in the other modules of this crate and are not composed here.

use crate::intersection::{P, crossings_for, intersection, isd, sight_triangle, signs_for, stripe, triangle_blocked};
use crate::js::JsHypot;
use crate::js::{arr, jnum, numf, string_of, truthy};
use crate::turnout::{crossover, curve_allowance, diverging_speed, envelope_at, min_spacing, turnout};
use serde_json::{Map, Value, json};

/// `FT`.
pub const FT: f64 = 0.3048;
const D2R: f64 = std::f64::consts::PI / 180.0;

/// `toM(units)`: metres per project unit.
pub fn to_m(units: &str) -> f64 {
    if units == "ft" { FT } else { 1.0 }
}
fn pt(v: Option<&Value>) -> P {
    P { x: numf(v.and_then(|p| p.get("x"))), y: numf(v.and_then(|p| p.get("y"))) }
}
fn jp(p: P) -> Value {
    json!({ "x": jnum(p.x), "y": jnum(p.y) })
}
fn pts_of(v: Option<&Value>) -> Vec<P> {
    arr(v).iter().map(|p| pt(Some(p))).collect()
}
fn pick(src: &Value, keys: &[&str]) -> Value {
    let mut m = Map::new();
    for k in keys {
        if let Some(v) = src.get(*k) {
            m.insert((*k).to_string(), v.clone());
        }
    }
    Value::Object(m)
}

/// `runJunction(j, units, { obstacles })` → `{ intersection, isd, triangles, crossings, problems }`.
pub fn run_junction(j: &Value, units: &str, obstacles: &Value) -> Value {
    let k = to_m(units);
    let legs_in = arr(j.get("legs"));
    let legs: Vec<Value> = legs_in
        .iter()
        .map(|l| {
            let mut m = pick(l, &["halfWidth", "length", "name"]);
            m["bearing"] = jnum(numf(l.get("bearing")) * D2R);
            if let Some(r) = l.get("radius").and_then(Value::as_f64).filter(|r| r.is_finite()) {
                m["radius"] = json!(r);
            }
            m
        })
        .collect();
    let radius = match j.get("radius") {
        None => 9.0,
        Some(v) => numf(Some(v)),
    };
    let curb = if j.get("curb").and_then(Value::as_str) == Some("3centre") { "3c" } else { "simple" };
    let centre = pt(j.get("centre"));
    let r = intersection(centre, &Value::Array(legs.clone()), radius, None, curb);
    let gap = j.get("speed").map_or(f64::NAN, |_| 0.0);
    let _ = gap;
    let d = isd(numf(j.get("speed")), j.get("gap").map_or(7.5, |g| numf(Some(g))), 0.0) / k;
    let mut tri: Vec<Value> = Vec::new();
    let mut problems: Vec<Value> = arr(r.get("problems")).to_vec();
    if legs.len() >= 3 {
        let rl = arr(r.get("legs"));
        for minor in rl.iter().skip(2) {
            let back = 4.5 / k;
            let dir_out = pt(minor.get("dir"));
            for sgn in [-1.0, 1.0] {
                let Some(l0) = rl.first() else { continue };
                let major = pt(l0.get("dir"));
                let towards = P { x: major.x * sgn, y: major.y * sgn };
                let setback = numf(l0.get("halfWidth"));
                let driver = P { x: centre.x + dir_out.x * (setback + back) + towards.x * 0.0, y: centre.y + dir_out.y * (setback + back) };
                let t = sight_triangle(driver, P { x: -dir_out.x, y: -dir_out.y }, towards, back, d);
                let hit = triangle_blocked(&t, obstacles);
                tri.push(
                    json!({ "leg": minor.get("name"), "side": sgn, "pts": t.iter().map(|p| jp(*p)).collect::<Vec<_>>(), "blocked": hit }),
                );
                if !hit.is_empty() {
                    problems.push(json!({ "code": "int.sight.blocked", "leg": minor.get("name"), "objects": hit, "need": jnum(d) }));
                }
            }
        }
    }
    let m = 1.0 / k;
    let style = j.get("crossings").and_then(Value::as_str);
    let crossings = if style == Some("continental") || style == Some("ladder") {
        crossings_for(
            &r,
            &json!({ "style": style, "gap": 1.5 * m, "stopGap": 1.2 * m, "length": 3.0 * m, "stopWidth": 0.6 * m, "bar": 0.4 * m, "barGap": 0.6 * m }),
        )
    } else {
        json!([])
    };
    json!({ "intersection": r, "isd": jnum(d), "triangles": tri, "crossings": crossings, "problems": problems })
}

/// `runStripe(item, line, units)` → `{ stripe, signs }`.
pub fn run_stripe(item: &Value, line: &[P], units: &str) -> Value {
    let m = 1.0 / to_m(units);
    let mut marking = Map::new();
    marking.insert("centre-double".into(), json!({ "width": 0.1 * m, "gapBetween": 0.1 * m }));
    marking.insert("centre-dashed".into(), json!({ "width": 0.1 * m, "dash": 3.0 * m, "gap": 9.0 * m }));
    marking.insert("lane-dashed".into(), json!({ "width": 0.1 * m, "dash": 3.0 * m, "gap": 9.0 * m }));
    marking.insert("edge".into(), json!({ "width": 0.1 * m }));
    marking.insert("lane-solid".into(), json!({ "width": 0.1 * m }));
    let plan = item.get("plan").cloned().unwrap_or(Value::Null);
    if let Some(own) = plan.get("marking").filter(|v| truthy(Some(v))).and_then(Value::as_object) {
        for (k, v) in own {
            marking.insert(k.clone(), v.clone());
        }
    }
    let mut p = plan.as_object().cloned().unwrap_or_default();
    p.insert("marking".into(), Value::Object(marking));
    let s = stripe(line, &Value::Object(p));
    let signs = signs_for(
        line,
        &json!({ "signs": item.get("signs").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!([])), "repeat": item.get("repeat").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!([])) }),
    );
    json!({ "stripe": s, "signs": signs })
}

/// `runTurnout(t)`: a turnout, or a crossover when `spacing > 0`.
pub fn run_turnout(t: &Value) -> Value {
    let keys = ["n", "gauge", "switchLength", "switchAngle"];
    if numf(t.get("spacing")) > 0.0 {
        let mut o = pick(t, &keys);
        o["spacing"] = t.get("spacing").cloned().unwrap_or(Value::Null);
        return crossover(&o);
    }
    let mut o = pick(t, &keys);
    if let Some(s) = t.get("side") {
        o["side"] = s.clone();
    }
    let r = turnout(&o);
    if r.get("ok") == Some(&Value::Bool(true)) {
        let speed = diverging_speed(numf(r.get("R")), None);
        let mut m = r.as_object().cloned().unwrap_or_default();
        m.insert("speed".into(), jnum(speed));
        Value::Object(m)
    } else {
        r
    }
}

/// `runClearance(c)`: a structure gauge on a curve: the outline tilted by the cant and widened by the curve's overhangs, and the least
/// track-centre spacing for two such tracks. Outline in metres (`o` right of the track, `z` above the rail).
pub fn run_clearance(c: &Value) -> Value {
    let radius = numf(c.get("radius"));
    let r = if radius > 0.0 { radius } else { f64::INFINITY };
    let mut o = pick(c, &["outline", "cant", "base", "length", "bogie", "curve"]);
    o["radius"] = jnum(r);
    let poly = envelope_at(&o);
    let al = if r.is_finite() { curve_allowance(r, numf(c.get("length")), numf(c.get("bogie"))) } else { (0.0, 0.0) };
    let straight = envelope_at(&pick(c, &["outline"]));
    let os: Vec<f64> = arr(c.get("outline")).iter().map(|p| numf(p.get("o"))).collect();
    let width = os.iter().copied().fold(f64::NEG_INFINITY, crate::js::max) - os.iter().copied().fold(f64::INFINITY, crate::js::min);
    let pp: Vec<(f64, f64)> = poly.iter().map(|p| (numf(p.get("o")), numf(p.get("z")))).collect();
    json!({ "polygon": poly, "straight": straight, "allowance": { "inside": jnum(al.0), "outside": jnum(al.1) }, "spacing": jnum(min_spacing(&pp, &pp, 20.0)), "width": jnum(width), "problems": [] })
}

/// `DRAWING_LAYERS`: the layers of the drawing and their colors.
pub const DRAWING_LAYERS: [(&str, &str); 11] = [
    ("C-ROAD-EDGE", "white"),
    ("C-ROAD-MARK-YELLOW", "yellow"),
    ("C-ROAD-MARK-WHITE", "white"),
    ("C-ROAD-XWALK", "cyan"),
    ("C-ROAD-SIGN", "green"),
    ("C-RAIL-TURNOUT", "orange"),
    ("C-RAIL-MAIN", "gray"),
    ("C-GEO-BORING", "brown"),
    ("C-GEO-PIT", "red"),
    ("C-GEO-PROBE", "blue"),
    ("C-GEO-TEXT", "white"),
];

/// `planEntities(points, units)`: the investigation plan as drawing entities (project unit): a circle with a cross, a rectangle, a
/// triangle, each with its name and levels, on layers of their own.
pub fn plan_entities(points: &[Value], units: &str) -> Vec<Value> {
    let mut ents = Vec::new();
    let r = 1.2 / to_m(units);
    for p in points {
        let kind = match p.get("kind").and_then(Value::as_str) {
            Some("pit") => "pit",
            Some("probe") => "probe",
            _ => "boring",
        };
        let (x, y) = (numf(p.get("x")), numf(p.get("y")));
        let of = p.get("id").cloned().unwrap_or(Value::Null);
        let poly = |layer: &str, pts: Vec<(f64, f64)>, closed: bool| json!({ "type": "poly", "layer": layer, "pts": pts.iter().map(|q| json!({ "x": jnum(q.0), "y": jnum(q.1) })).collect::<Vec<_>>(), "closed": closed, "elev": 0, "of": of });
        if kind == "pit" {
            ents.push(poly(
                "C-GEO-PIT",
                vec![(x - r * 1.3, y - r * 0.8), (x + r * 1.3, y - r * 0.8), (x + r * 1.3, y + r * 0.8), (x - r * 1.3, y + r * 0.8)],
                true,
            ));
        } else if kind == "probe" {
            ents.push(poly("C-GEO-PROBE", vec![(x, y + r), (x + r, y - r * 0.8), (x - r, y - r * 0.8)], true));
        } else {
            let ring = (0..16)
                .map(|i| {
                    (x + r * (f64::from(i) * std::f64::consts::PI / 8.0).cos(), y + r * (f64::from(i) * std::f64::consts::PI / 8.0).sin())
                })
                .collect();
            ents.push(poly("C-GEO-BORING", ring, true));
            ents.push(poly("C-GEO-BORING", vec![(x - r, y), (x + r, y)], false));
            ents.push(poly("C-GEO-BORING", vec![(x, y - r), (x, y + r)], false));
        }
        let f = |v: Option<&Value>| crate::js::num_to_string(crate::js::str_to_number(&crate::js::to_fixed(numf(v), 2)));
        ents.push(json!({ "type": "text", "layer": "C-GEO-TEXT", "x": jnum(x + r * 1.6), "y": jnum(y), "h": jnum(0.6 / to_m(units)), "rot": 0, "text": format!("{} {} / {}", string_of(p.get("name")), f(p.get("z")), f(p.get("depth"))), "align": "left", "of": of }));
    }
    ents
}

/// The point and unit direction at distance `d` along a polyline.
fn along(line: &[P], d: f64) -> Option<(P, P)> {
    let mut acc = 0.0;
    for i in 1..line.len() {
        let (a, b) = (line[i - 1], line[i]);
        let l = (b.x - a.x).hypot2(b.y - a.y);
        if l > 0.0 && (d <= acc + l || i == line.len() - 1) {
            let u = crate::js::max(0.0, crate::js::min(1.0, (d - acc) / l));
            return Some((P { x: a.x + (b.x - a.x) * u, y: a.y + (b.y - a.y) * u }, P { x: (b.x - a.x) / l, y: (b.y - a.y) / l }));
        }
        acc += l;
    }
    None
}

/// `runDrawing(geo, units, lineOf)` → `{ entities, notes, layers }`: junctions, striping, signs, crossings and turnouts as plan entities
/// (dxf.js shapes). `line_of(alignmentId)` → the alignment's line in the project unit, or `None`.
pub fn run_drawing(geo: &Value, units: &str, line_of: &dyn Fn(&str) -> Option<Vec<P>>) -> Value {
    let mut ents: Vec<Value> = Vec::new();
    let mut notes: Vec<Value> = Vec::new();
    let no = |v: &Value| v.get("show").and_then(Value::as_str) == Some("no");
    for j in arr(geo.get("junctions")) {
        if no(j) {
            continue;
        }
        let r = run_junction(j, units, &json!([]));
        if arr(r.get("intersection").and_then(|i| i.get("pavement"))).is_empty() {
            continue;
        }
        let of = j.get("id").cloned().unwrap_or(Value::Null);
        ents.push(
            json!({ "type": "poly", "layer": "C-ROAD-EDGE", "pts": r["intersection"]["pavement"], "closed": true, "elev": 0, "of": of }),
        );
        for c in arr(r.get("crossings")) {
            for b in arr(c.get("bars")) {
                ents.push(json!({ "type": "poly", "layer": "C-ROAD-XWALK", "pts": b, "closed": true, "elev": 0, "of": of }));
            }
            ents.push(
                json!({ "type": "poly", "layer": "C-ROAD-MARK-WHITE", "pts": c.get("stopBar"), "closed": true, "elev": 0, "of": of }),
            );
        }
    }
    for s in arr(geo.get("stripes")) {
        if no(s) {
            continue;
        }
        let line = line_of(&string_of(s.get("alignment"))).filter(|l| l.len() >= 2);
        let Some(line) = line else {
            notes.push(json!({ "code": "geo.draw.noalignment", "item": s.get("id") }));
            continue;
        };
        let r = run_stripe(s, &line, units);
        let of = s.get("id").cloned().unwrap_or(Value::Null);
        for it in arr(r.get("stripe").and_then(|x| x.get("items"))) {
            let layer = if it.get("colour").and_then(Value::as_str) == Some("yellow") { "C-ROAD-MARK-YELLOW" } else { "C-ROAD-MARK-WHITE" };
            ents.push(json!({ "type": "poly", "layer": layer, "pts": it.get("pts"), "closed": false, "elev": 0, "of": of }));
        }
        for g in arr(r.get("signs").and_then(|x| x.get("signs"))) {
            ents.push(json!({ "type": "point", "layer": "C-ROAD-SIGN", "x": g.get("x"), "y": g.get("y"), "z": 0, "of": of }));
            ents.push(json!({ "type": "text", "layer": "C-ROAD-SIGN", "x": g.get("x"), "y": g.get("y"), "h": jnum(0.6 / to_m(units)), "rot": 0, "text": g.get("code"), "align": "left", "of": of }));
        }
    }
    for t in arr(geo.get("turnouts")) {
        if no(t) || !truthy(t.get("alignment")) {
            continue;
        }
        let line = line_of(&string_of(t.get("alignment"))).filter(|l| l.len() >= 2);
        let Some(line) = line else {
            notes.push(json!({ "code": "geo.draw.noalignment", "item": t.get("id") }));
            continue;
        };
        let r = run_turnout(t);
        let tt = r.get("turnout").filter(|v| truthy(Some(v))).unwrap_or(&r);
        if r.get("ok") != Some(&Value::Bool(true)) {
            continue;
        }
        let k = to_m(units);
        let Some((p, d)) = along(&line, numf(t.get("station"))) else { continue };
        let place = |x: f64, y: f64| P { x: p.x + (d.x * x - d.y * y) / k, y: p.y + (d.y * x + d.x * y) / k };
        let len = [r.get("length"), tt.get("length")]
            .into_iter()
            .flatten()
            .map(|v| numf(Some(v)))
            .find(|v| *v != 0.0 && !v.is_nan())
            .unwrap_or(0.0);
        let of = t.get("id").cloned().unwrap_or(Value::Null);
        ents.push(json!({ "type": "poly", "layer": "C-RAIL-MAIN", "pts": [jp(place(0.0, 0.0)), jp(place(len, 0.0))], "closed": false, "elev": 0, "of": of }));
        let centre: Vec<Value> = arr(tt.get("centre")).iter().map(|q| jp(place(numf(q.get("x")), numf(q.get("y"))))).collect();
        ents.push(json!({ "type": "poly", "layer": "C-RAIL-TURNOUT", "pts": centre, "closed": false, "elev": 0, "of": of }));
    }
    if arr(geo.get("plans")).iter().any(|p| !no(p)) {
        ents.extend(plan_entities(arr(geo.get("borings")), units));
    }
    json!({ "entities": ents, "notes": notes, "layers": DRAWING_LAYERS.iter().map(|(n, c)| json!({ "name": n, "color": c })).collect::<Vec<_>>() })
}

/// `pts_of` for callers that hold a polyline as JSON.
pub fn line_from_json(v: Option<&Value>) -> Vec<P> {
    pts_of(v)
}

// ------------------------------------------------------------------ the soil runs (geotech.rs works on JSON too)
fn scaled(v: Option<&Value>, k: f64) -> Value {
    jnum(numf(v) * k)
}
fn pl(line: &Value, k: f64) -> Value {
    Value::Array(arr(Some(line)).iter().map(|p| json!({ "x": scaled(p.get("x"), k), "y": scaled(p.get("y"), k) })).collect())
}
fn set(v: &mut Value, key: &str, x: Value) {
    if let Some(m) = v.as_object_mut() {
        m.insert(key.to_string(), x);
    }
}
fn is_none(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null))
}

/// `runProfile(geo, sectionId, units, { step })` → `{ section, profile, k }` (the profile has its `stations`), or `None` when the section
/// does not exist.
pub fn run_profile(geo: &Value, section_id: &Value, units: &str, step: Option<f64>) -> Option<Value> {
    let sec = arr(geo.get("sections")).iter().find(|s| s.get("id") == Some(section_id) && s.get("id").is_some())?.clone();
    let k = to_m(units);
    let borings: Vec<Value> = arr(geo.get("borings"))
        .iter()
        .map(|b| {
            let mut o = b.clone();
            for key in ["x", "y", "z", "depth"] {
                set(&mut o, key, scaled(b.get(key), k));
            }
            set(&mut o, "water", if b.get("water") == Some(&Value::Null) { Value::Null } else { scaled(b.get("water"), k) });
            let layers: Vec<Value> = arr(b.get("layers"))
                .iter()
                .map(|l| {
                    let mut lo = l.clone();
                    set(&mut lo, "from", scaled(l.get("from"), k));
                    set(&mut lo, "to", scaled(l.get("to"), k));
                    lo
                })
                .collect();
            set(&mut o, "layers", Value::Array(layers));
            o
        })
        .collect();
    let line = pl(sec.get("line").unwrap_or(&Value::Null), k);
    let width = numf(sec.get("width")) * k;
    let mut prof = crate::geotech::section_profile(&borings, &line, Some(&json!({ "width": jnum(width) })));
    let length = numf(prof.get("length"));
    let unit_step = match step.filter(|s| *s != 0.0 && !s.is_nan()) {
        Some(s) => s * k,
        None => crate::js::max(length / 40.0, 0.5),
    };
    let n = crate::js::max(2.0, crate::js::round(length / unit_step));
    let n_us = if n.is_finite() { n as usize } else { 2 };
    let stations: Vec<Value> = (0..=n_us)
        .map(|i| {
            let sta = (length * i as f64) / n;
            json!({ "sta": jnum(sta), "stack": crate::geotech::stack_at(&prof, sta) })
        })
        .collect();
    set(&mut prof, "stations", Value::Array(stations));
    Some(json!({ "section": sec, "profile": prof, "k": k }))
}

fn mean_z(line: &[Value]) -> f64 {
    line.iter().fold(0.0, |s, q| s + numf(q.get("z"))) / line.len() as f64
}

/// `slopeGeometry(geo, slope, units, ground)` → `{ geom, profile, k, problems }` for `geotech.bishop` (metres), or `{ problems }` when
/// the section or the ground is missing. `ground(x, y)` is the surface's `elevationAt` (project unit; `None` = off the surface).
pub fn slope_geometry(geo: &Value, slope: &Value, units: &str, ground: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> Value {
    let points = 80usize;
    let Some(p) = run_profile(geo, slope.get("section").unwrap_or(&Value::Null), units, None) else {
        return json!({ "problems": [{ "code": "geo.slope.nosection" }] });
    };
    let (profile, k) = (p["profile"].clone(), numf(p.get("k")));
    let l = numf(profile.get("length"));
    let Some(ground) = ground else { return json!({ "problems": [{ "code": "geo.slope.noground" }] }) };
    let line: Vec<(f64, f64)> = arr(p["section"].get("line")).iter().map(|q| (numf(q.get("x")) * k, numf(q.get("y")) * k)).collect();
    let pos = |d: f64| -> (f64, f64) {
        let mut acc = 0.0;
        for i in 1..line.len() {
            let (a, b) = (line[i - 1], line[i]);
            let len = (b.0 - a.0).hypot2(b.1 - a.1);
            if d <= acc + len || i == line.len() - 1 {
                let u = crate::js::max(0.0, crate::js::min(1.0, (d - acc) / len));
                return (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
            }
            acc += len;
        }
        line.first().copied().unwrap_or((f64::NAN, f64::NAN))
    };
    let gz = |d: f64| -> f64 {
        let q = pos(d);
        ground(q.0 / k, q.1 / k).map_or(f64::NAN, |v| v * k)
    };
    let mut gp: Vec<(f64, f64)> = Vec::new();
    for i in 0..=points {
        let d = (l * i as f64) / points as f64;
        let z = gz(d);
        if z.is_finite() {
            gp.push((d, z));
        }
    }
    if gp.len() < 3 {
        return json!({ "problems": [{ "code": "geo.slope.noground" }] });
    }
    let gp_json = |g: &[(f64, f64)]| Value::Array(g.iter().map(|q| json!({ "x": jnum(q.0), "z": jnum(q.1) })).collect());
    let units_: Vec<Value> = arr(profile.get("strata")).iter().map(|s| s.get("unit").cloned().unwrap_or(Value::Null)).collect();
    let top_line = |unit: &Value| -> Vec<Value> {
        let mut pts = Vec::new();
        for i in 0..=points {
            let d = (l * i as f64) / points as f64;
            let stack = crate::geotech::stack_at(&profile, d);
            if let Some(st) = arr(Some(&stack)).iter().find(|q| q.get("unit") == Some(unit)) {
                let gzv = gp[crate::js::min(i as f64, (gp.len() - 1) as f64) as usize].1;
                pts.push(json!({ "x": jnum(d), "z": jnum(crate::js::min(numf(st.get("top")), gzv)) }));
            }
        }
        pts
    };
    let mats = slope.get("materials").filter(|m| truthy(Some(m))).cloned().unwrap_or(json!({}));
    let mut by_unit: Vec<(String, Value)> = Vec::new();
    for b in arr(geo.get("borings")) {
        for lay in arr(b.get("layers")) {
            let u = string_of(lay.get("unit"));
            if !by_unit.iter().any(|(n, _)| *n == u) {
                by_unit.push((u, lay.clone()));
            }
        }
    }
    let mut order: Vec<(Value, Vec<Value>)> = units_.iter().map(|u| (u.clone(), top_line(u))).filter(|(_, tl)| !tl.is_empty()).collect();
    crate::js::sort_by(&mut order, |a, b| mean_z(&b.1) - mean_z(&a.1));
    let mut layers: Vec<Value> = Vec::new();
    for (u, tl) in &order {
        let key = string_of(Some(u));
        let m = mats
            .get(&key)
            .filter(|m| truthy(Some(m)))
            .cloned()
            .or_else(|| by_unit.iter().find(|(n, _)| *n == key).map(|(_, v)| v.clone()))
            .unwrap_or(json!({ "gamma": 18, "c": 0, "phi": 28 }));
        let top =
            if tl.len() > 1 { tl.clone() } else { vec![json!({ "x": 0, "z": tl[0]["z"] }), json!({ "x": jnum(l), "z": tl[0]["z"] })] };
        let mut o = json!({ "name": u, "top": top, "gamma": m.get("gamma"), "c": m.get("c"), "phi": m.get("phi") });
        if let Some(cu) = m.get("cu") {
            o["cu"] = cu.clone();
        }
        layers.push(o);
    }
    if layers.is_empty() {
        layers.push(json!({ "name": "soil", "top": gp_json(&gp), "gamma": 18, "c": 5, "phi": 28 }));
    }
    layers[0]["top"] = gp_json(&gp);
    let gmin = gp.iter().fold(f64::INFINITY, |a, q| crate::js::min(a, q.1));
    let gmax = gp.iter().fold(f64::NEG_INFINITY, |a, q| crate::js::max(a, q.1));
    let floor = match slope.get("floor") {
        Some(f) if !f.is_null() => numf(Some(f)) * k,
        _ => {
            let bz =
                arr(profile.get("borings")).iter().fold(f64::INFINITY, |a, b| crate::js::min(a, numf(b.get("z")) - numf(b.get("depth"))));
            crate::js::min(bz, gmin - 0.5 * (gmax - gmin))
        }
    };
    let ru = slope.get("ru").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!(0));
    let surcharge: Vec<Value> = arr(slope.get("surcharge").filter(|v| truthy(Some(v))))
        .iter()
        .map(|s| json!({ "x0": scaled(s.get("x0"), k), "x1": scaled(s.get("x1"), k), "q": s.get("q") }))
        .collect();
    let water = if is_none(slope.get("water")) { Value::Null } else { scaled(slope.get("water"), k) };
    let problems = profile.get("problems").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!([]));
    json!({ "geom": { "ground": gp_json(&gp), "layers": layers, "water": water, "ru": ru, "surcharge": surcharge, "floor": jnum(floor) }, "profile": profile, "k": k, "problems": problems })
}

/// `runSlope(geo, slope, units, ground, { circle, slices })` → `{ geom, fs, critical, problems, k, … }`: the factor of safety of one
/// circle (`circle` = `{ xc, zc, R }` in the project unit) or of the critical circle of a search.
pub fn run_slope(
    geo: &Value,
    slope: &Value,
    units: &str,
    ground: Option<&dyn Fn(f64, f64) -> Option<f64>>,
    circle: Option<&Value>,
    slices: f64,
) -> Value {
    let g = slope_geometry(geo, slope, units, ground);
    let Some(geom) = g.get("geom").cloned() else { return json!({ "problems": g.get("problems") }) };
    let k = numf(g.get("k"));
    let mut o = Map::new();
    if let Some(m) = slope.get("method") {
        o.insert("method".into(), m.clone());
    }
    if let Some(kh) = slope.get("kh") {
        o.insert("kh".into(), kh.clone());
    }
    o.insert("slices".into(), jnum(slices));
    if let Some(c) = circle.filter(|c| truthy(Some(c))) {
        let r = crate::geotech::bishop(
            &geom,
            &json!({ "xc": scaled(c.get("xc"), k), "zc": scaled(c.get("zc"), k), "R": scaled(c.get("R"), k) }),
            Some(&Value::Object(o)),
        );
        let mut crit = Map::new();
        crit.insert("circle".into(), c.clone());
        for key in ["fs", "xl", "xr"] {
            if let Some(v) = r.get(key) {
                crit.insert(key.into(), v.clone());
            }
        }
        let mut out = Map::new();
        out.insert("geom".into(), geom);
        if let Some(v) = r.get("fs") {
            out.insert("fs".into(), v.clone());
        }
        out.insert("critical".into(), Value::Object(crit));
        if let Some(v) = r.get("problems") {
            out.insert("problems".into(), v.clone());
        }
        out.insert("k".into(), jnum(k));
        return Value::Object(out);
    }
    o.insert("nx".into(), json!(14));
    o.insert("nz".into(), json!(10));
    o.insert("nr".into(), json!(14));
    let r = crate::geotech::search_slip(&geom, Some(&Value::Object(o)));
    let crit = r.get("critical").filter(|c| truthy(Some(c))).cloned();
    let mut problems: Vec<Value> = arr(r.get("problems")).to_vec();
    if let Some(c) = &crit {
        problems.extend(arr(c.get("problems")).iter().cloned());
        let fs = numf(c.get("fs"));
        if fs < crate::geotech::FS_TARGETS.long {
            problems.push(json!({ "code": "geo.slope.low", "value": jnum(fs), "limit": crate::geotech::FS_TARGETS.long }));
        }
    }
    json!({ "geom": geom, "fs": crit.as_ref().map_or(jnum(f64::NAN), |c| c.get("fs").cloned().unwrap_or(Value::Null)), "critical": crit, "grid": r.get("grid"), "problems": problems, "k": k, "tried": r.get("tried") })
}

/// `runSettlement(geo, settle, units)` → `{ consolidation, immediate, total, rows, time, problems }`, or `{ problems }` when the boring is
/// missing (a probe has no layers to settle).
pub fn run_settlement(geo: &Value, s: &Value, units: &str) -> Value {
    let Some(b) = arr(geo.get("borings"))
        .iter()
        .find(|x| x.get("id") == s.get("boring") && x.get("id").is_some() && x.get("kind").and_then(Value::as_str) != Some("probe"))
    else {
        return json!({ "problems": [{ "code": "geo.settle.noboring" }] });
    };
    let k = to_m(units);
    let bz = numf(b.get("z"));
    let layers: Vec<Value> = arr(b.get("layers"))
        .iter()
        .map(|l| {
            let mut o = Map::new();
            o.insert("top".into(), jnum((bz - numf(l.get("from"))) * k));
            o.insert("bottom".into(), jnum((bz - numf(l.get("to"))) * k));
            for key in ["gamma", "gammaSat", "cc", "cs", "e0", "sigmaC", "es", "nu", "cv"] {
                if let Some(v) = l.get(key) {
                    o.insert(key.into(), v.clone());
                }
            }
            Value::Object(o)
        })
        .collect();
    let Some(first) = layers.first() else { return json!({ "problems": [{ "code": "geo.settle.noboring" }] }) };
    let top0 = numf(first.get("top"));
    let water = if !is_none(s.get("water")) {
        jnum((bz - numf(s.get("water"))) * k)
    } else if b.get("water") != Some(&Value::Null) {
        jnum((bz - numf(b.get("water"))) * k)
    } else {
        Value::Null
    };
    let load = s.get("load").cloned().unwrap_or(Value::Null);
    let depth_in = numf(load.get("depth"));
    let base = top0 + (if truthy(load.get("depth")) { depth_in } else { 0.0 }) * 0.0;
    let mut lo = Map::new();
    lo.insert("q".into(), load.get("q").cloned().unwrap_or(Value::Null));
    lo.insert("B".into(), scaled(load.get("B"), k));
    lo.insert("L".into(), scaled(load.get("L"), k));
    lo.insert("depth".into(), jnum(base - crate::js::max(depth_in, 0.0) * k));
    for key in ["at", "method"] {
        if let Some(v) = load.get(key) {
            lo.insert(key.into(), v.clone());
        }
    }
    let res = crate::geotech::settlement(
        &json!({ "layers": layers, "load": Value::Object(lo), "water": water, "ground": jnum(top0), "step": 1 }),
    );
    let clay: Vec<&Value> = arr(b.get("layers")).iter().filter(|l| truthy(l.get("cv")) && truthy(l.get("cc"))).collect();
    let consolidation = numf(res.get("consolidation"));
    let time = if let (Some(l), true) = (clay.first(), consolidation > 0.0) {
        let h = ((numf(l.get("to")) - numf(l.get("from"))) * k) / 2.0;
        let cv = numf(l.get("cv"));
        let tf = crate::geotech::time_for;
        json!({ "t50": jnum(tf(0.5, h, cv)), "t90": jnum(tf(0.9, h, cv)), "curve": crate::geotech::time_curve(consolidation, h, cv, tf(0.95, h, cv), Some(20.0)), "Hdr": jnum(h), "cv": l.get("cv") })
    } else {
        Value::Null
    };
    let total = numf(res.get("total"));
    let problems = if total > 0.025 { json!([{ "code": "geo.settle.total", "value": jnum(total), "limit": 0.025 }]) } else { json!([]) };
    let mut out = res.as_object().cloned().unwrap_or_default();
    out.insert("time".into(), time);
    out.insert("problems".into(), problems);
    Value::Object(out)
}

/// `runNet(net, opts)`: a network adjusted by least squares; a FREE network (`net.free === 'yes'`) has its datum held by the least that
/// fixes it. `points` = the net's points in the order of the JS object's entries (`[id, { x, y, fixed?, sx?, sy? }]`), `obs` its observations.
pub fn run_net(points: &[(String, Value)], free: bool, obs: &[Value], opts: crate::adjust::AdjustOpts) -> Value {
    use crate::adjust::{Obs, Pt, adjust_network, minimal_constraints};
    let pts: Vec<(String, Pt)> = points.iter().map(|(id, p)| (id.clone(), Pt::from_json(p))).collect();
    let ob: Vec<Obs> = obs.iter().map(Obs::from_json).collect();
    let start = if free { minimal_constraints(&pts, &ob) } else { pts };
    adjust_network(&start, &ob, opts).to_json()
}
