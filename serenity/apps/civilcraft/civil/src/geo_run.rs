//! geo-run.js — the one place the junction, striping, turnout, clearance and investigation-plan calculations are run from a saved item
//! (0.8 EG.9/10/11/27/28 and CV.1), and the drawing of them as plan entities. Items are what geo-state.js keeps, in the PROJECT's length unit;
//! `units` is `m` or `ft` and every engine works in metres. Items and results are JSON (`serde_json::Value`).
//!
//! Ported here: `runJunction`, `runStripe`, `runTurnout`, `runClearance`, `planEntities`, `runDrawing` (with its layers). The ones that run
//! the soil, mining, telecom and network engines are in the other modules of this crate and are not composed here.

use crate::intersection::{P, crossings_for, intersection, isd, sight_triangle, signs_for, stripe, triangle_blocked};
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
                tri.push(json!({ "leg": minor.get("name"), "side": sgn, "pts": t.iter().map(|p| jp(*p)).collect::<Vec<_>>(), "blocked": hit }));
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
    let signs = signs_for(line, &json!({ "signs": item.get("signs").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!([])), "repeat": item.get("repeat").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!([])) }));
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
        let poly = |layer: &str, pts: Vec<(f64, f64)>, closed: bool| {
            json!({ "type": "poly", "layer": layer, "pts": pts.iter().map(|q| json!({ "x": jnum(q.0), "y": jnum(q.1) })).collect::<Vec<_>>(), "closed": closed, "elev": 0, "of": of })
        };
        if kind == "pit" {
            ents.push(poly("C-GEO-PIT", vec![(x - r * 1.3, y - r * 0.8), (x + r * 1.3, y - r * 0.8), (x + r * 1.3, y + r * 0.8), (x - r * 1.3, y + r * 0.8)], true));
        } else if kind == "probe" {
            ents.push(poly("C-GEO-PROBE", vec![(x, y + r), (x + r, y - r * 0.8), (x - r, y - r * 0.8)], true));
        } else {
            let ring = (0..16).map(|i| (x + r * (f64::from(i) * std::f64::consts::PI / 8.0).cos(), y + r * (f64::from(i) * std::f64::consts::PI / 8.0).sin())).collect();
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
        let l = (b.x - a.x).hypot(b.y - a.y);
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
        ents.push(json!({ "type": "poly", "layer": "C-ROAD-EDGE", "pts": r["intersection"]["pavement"], "closed": true, "elev": 0, "of": of }));
        for c in arr(r.get("crossings")) {
            for b in arr(c.get("bars")) {
                ents.push(json!({ "type": "poly", "layer": "C-ROAD-XWALK", "pts": b, "closed": true, "elev": 0, "of": of }));
            }
            ents.push(json!({ "type": "poly", "layer": "C-ROAD-MARK-WHITE", "pts": c.get("stopBar"), "closed": true, "elev": 0, "of": of }));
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
        let len = [r.get("length"), tt.get("length")].into_iter().flatten().map(|v| numf(Some(v))).find(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0);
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
