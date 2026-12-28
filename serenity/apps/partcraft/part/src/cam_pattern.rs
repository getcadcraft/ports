//! cam-pattern.js — the same part at more places (0.15 MW.727, "Pattern of the setup"), the part slice PAR-003 needs:
//! the setup's pattern table
//! `{kind 'grid' | 'list', nx, ny, dx, dy, list [[x, y]…], order 'op' | 'place', off [index…]}` (absent = one place),
//! its untrusted reader [`clean_pattern`] and [`places_of`]. Offsets are in the setup's work plane (X and Y of the
//! program, square to the tool axis); the first place is always the part where it stands (0, 0). The program copier follows:
//! [`parse_places`], [`shift_move`], [`place_sections`], [`place_problems`], [`placed_model`] (with [`placed_height_at`])
//! and [`placed_cell`].

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

/// Limits: grid count per axis, places in all, span in mm, cells for the simulation grid.
pub const PATTERN_LIMITS: (f64, f64, f64, f64) = (50.0, 200.0, 5000.0, 1e6);

fn range(what: &str) -> String {
    t("mfg.study.range", &[("what", F::S(what.to_string()))])
}
fn num(v: Option<&Value>, lo: f64, hi: f64, what: &str) -> Result<f64, String> {
    match v.and_then(|x| jv::as_num(Some(x))) {
        Some(x) if x.is_finite() && x >= lo && x <= hi => Ok(x),
        _ => Err(range(what)),
    }
}
fn nullish_or(j: &Value, k: &str, default: f64) -> Value {
    match j.get(k) {
        None | Some(Value::Null) => jv::num(default),
        Some(v) => v.clone(),
    }
}

/// `cleanPattern(j)`: a setup's pattern from untrusted data → the cleaned pattern (throws with words out of range).
pub fn clean_pattern(j: Option<&Value>) -> Result<Value, String> {
    let Some(j) = j.filter(|v| jv::is_obj_like(Some(v))) else { return Err(range("pattern")) };
    let list = j.get("list");
    let nx = num(Some(&nullish_or(j, "nx", 1.0)), 1.0, PATTERN_LIMITS.0, "pattern.nx")?;
    let ny = num(Some(&nullish_or(j, "ny", 1.0)), 1.0, PATTERN_LIMITS.0, "pattern.ny")?;
    let dx = num(Some(&nullish_or(j, "dx", 0.0)), -PATTERN_LIMITS.2, PATTERN_LIMITS.2, "pattern.dx")?;
    let dy = num(Some(&nullish_or(j, "dy", 0.0)), -PATTERN_LIMITS.2, PATTERN_LIMITS.2, "pattern.dy")?;
    let kind = if jv::is_str(j.get("kind"), "list") { "list" } else { "grid" };
    let order = if jv::is_str(j.get("order"), "place") { "place" } else { "op" };
    if !js::is_integer(nx) || !js::is_integer(ny) {
        return Err(range("pattern.count"));
    }
    let mut places: Vec<Value> = Vec::new();
    if let Some(lv) = list {
        let Some(arr) = lv.as_array().filter(|a| js::f(a.len()) <= PATTERN_LIMITS.1) else {
            return Err(t("mfg.pattern.err.many", &[("n", F::N(PATTERN_LIMITS.1))]));
        };
        for q in arr {
            let Some(pair) = q.as_array().filter(|p| p.len() == 2) else { return Err(range("pattern.list")) };
            let x = num(Some(&pair[0]), -PATTERN_LIMITS.2, PATTERN_LIMITS.2, "pattern.list")?;
            let y = num(Some(&pair[1]), -PATTERN_LIMITS.2, PATTERN_LIMITS.2, "pattern.list")?;
            places.push(jv::pt2([x, y]));
        }
    }
    let mut out = jv::obj(vec![
        ("kind", kind.into()),
        ("nx", jv::num(nx)),
        ("ny", jv::num(ny)),
        ("dx", jv::num(dx)),
        ("dy", jv::num(dy)),
        ("list", Value::Array(places)),
        ("order", order.into()),
        ("off", Value::Array(vec![])),
    ]);
    if kind == "grid" {
        if nx * ny > PATTERN_LIMITS.1 {
            return Err(t("mfg.pattern.err.many", &[("n", F::N(PATTERN_LIMITS.1))]));
        }
        if (nx > 1.0 && dx == 0.0) || (ny > 1.0 && dy == 0.0) {
            return Err(t("mfg.pattern.err.zero", &[]));
        }
        if ((nx - 1.0) * dx).abs() > PATTERN_LIMITS.2 || ((ny - 1.0) * dy).abs() > PATTERN_LIMITS.2 {
            return Err(t("mfg.pattern.err.span", &[("n", F::N(PATTERN_LIMITS.2))]));
        }
    }
    let n = offsets_of(&out).len();
    if js::f(n) > PATTERN_LIMITS.1 {
        return Err(t("mfg.pattern.err.many", &[("n", F::N(PATTERN_LIMITS.1))]));
    }
    if let Some(off) = j.get("off").and_then(Value::as_array) {
        let mut seen: Vec<usize> = Vec::new();
        for i in off {
            if let Some(v) = i.as_f64()
                && js::is_integer(v)
                && v >= 0.0
                && js::f(n) > v
            {
                let idx = js::i64_of(v) as usize;
                if !seen.contains(&idx) {
                    seen.push(idx);
                }
            }
        }
        seen.sort_unstable();
        if seen.len() >= n {
            seen.retain(|i| *i != 0);
        }
        jv::set(&mut out, "off", Value::Array(seen.into_iter().map(Value::from).collect()));
    }
    Ok(out)
}

/// Every place's offset, the first (0, 0) always first; a typed place given twice counts once.
fn offsets_of(p: &Value) -> Vec<[f64; 2]> {
    if jv::is_str(p.get("kind"), "grid") {
        let nx = jv::n(p, "nx");
        let ny = jv::n(p, "ny");
        let dx = jv::n(p, "dx");
        let dy = jv::n(p, "dy");
        let mut out = Vec::new();
        let mut j = 0.0;
        while j < ny {
            let mut i = 0.0;
            while i < nx {
                out.push([i * dx + 0.0, j * dy + 0.0]);
                i += 1.0;
            }
            j += 1.0;
        }
        return out;
    }
    let mut out = vec![[0.0, 0.0]];
    let mut seen: Vec<String> = vec!["0,0".to_string()];
    for q in jv::arr(p.get("list")) {
        let Some(pair) = q.as_array().filter(|a| a.len() == 2) else { continue };
        let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64()) else { continue };
        let (x, y) = (x + 0.0, y + 0.0);
        let key = format!("{},{}", js::num_str(x), js::num_str(y));
        if !seen.contains(&key) {
            seen.push(key);
            out.push([x, y]);
        }
    }
    out
}

/// `placesOf(pattern)`: `[{n (1-based), x, y, on}]`.
pub fn places_of(pattern: &Value) -> Vec<Value> {
    let off: Vec<usize> = jv::arr(pattern.get("off")).iter().filter_map(|v| v.as_f64().and_then(|x| js::idx(x))).collect();
    offsets_of(pattern)
        .iter()
        .enumerate()
        .map(|(i, [x, y])| {
            jv::obj(vec![("n", jv::num(js::f(i + 1))), ("x", jv::num(*x)), ("y", jv::num(*y)), ("on", Value::Bool(!off.contains(&i)))])
        })
        .collect()
}

/// `parsePlaces(text)`: the typed places box, one "x, y" per line (commas, semicolons or spaces between) → `Ok(list)`
/// or `Err(line)` (1-based, the first line not read).
pub fn parse_places(text: &str) -> Result<Vec<[f64; 2]>, usize> {
    let mut list = Vec::new();
    let norm = text.replace("\r\n", "\n");
    for (i, line) in norm.split('\n').enumerate() {
        let t = js::trim(line);
        if t.is_empty() {
            continue;
        }
        let w: Vec<&str> = t.split(|c: char| js::is_ws(c) || c == ',' || c == ';').filter(|x| !x.is_empty()).collect();
        let v: Vec<f64> = w.iter().map(|x| js::str_num(x)).collect();
        if w.len() != 2 || !v.iter().all(|x| x.is_finite() && x.abs() <= PATTERN_LIMITS.2) {
            return Err(i + 1);
        }
        list.push([v[0], v[1]]);
    }
    Ok(list)
}

fn shift_pt(p: &Value, x: f64, y: f64) -> Value {
    let a = jv::arr(Some(p));
    let g = |k: usize| a.get(k).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
    if a.len() > 2 { jv::nums(&[g(0) + x, g(1) + y, g(2)]) } else { jv::nums(&[g(0) + x, g(1) + y]) }
}

/// `shiftMove(m, x, y)`: one move moved by (x, y) in the work plane: its end, an arc's centre, a drill cycle's points.
pub fn shift_move(m: &Value, x: f64, y: f64) -> Value {
    let mut out = m.clone();
    if jv::truthy(m.get("p")) {
        jv::set(&mut out, "p", shift_pt(&m["p"], x, y));
    }
    if jv::truthy(m.get("c")) {
        jv::set(&mut out, "c", shift_pt(&m["c"], x, y));
    }
    if let Some(h) = m.get("holes").filter(|h| jv::truthy(Some(h))) {
        let list: Vec<Value> = jv::arr(Some(h))
            .iter()
            .map(|hh| {
                let mut o = hh.clone();
                jv::set(&mut o, "at", shift_pt(hh.get("at").unwrap_or(&Value::Null), x, y));
                o
            })
            .collect();
        jv::set(&mut out, "holes", Value::Array(list));
    }
    out
}

/// `placeSections(paths, places, order)`: the program's sections copied to every place that is on. A section with moves
/// is copied; a probing step is run once, on the part where it stands; a manual G-code step is written once (order
/// 'op') or once per place (order 'place'). A copied section carries `place` {n, of, x, y}; all but the first of an
/// operation carry `copy` and no warnings or info.
pub fn place_sections(paths: &[Value], places: &[Value], order: &str) -> Vec<Value> {
    let on: Vec<&Value> = places.iter().filter(|p| jv::truthy(p.get("on"))).collect();
    let of = places.len();
    let copies = |ph: &Value| {
        ph.get("op").and_then(|o| o.get("type")).and_then(Value::as_str) != Some("probe") && !jv::arr(ph.get("moves")).is_empty()
    };
    let mut seen: Vec<String> = Vec::new();
    let mut copy = |ph: &Value, pl: &Value| -> Value {
        let id = js::str_of(ph.get("op").and_then(|o| o.get("id")));
        let first = !seen.contains(&id);
        if first {
            seen.push(id);
        }
        let (px, py) = (jv::n(pl, "x"), jv::n(pl, "y"));
        let shifted = px != 0.0 || py != 0.0;
        let mut out = ph.clone();
        let moves: Vec<Value> = jv::arr(ph.get("moves")).iter().map(|m| if shifted { shift_move(m, px, py) } else { m.clone() }).collect();
        if shifted && jv::truthy(ph.get("breaks")) {
            let br: Vec<Value> = jv::arr(ph.get("breaks"))
                .iter()
                .map(|q| {
                    let mut o = q.clone();
                    for k in ["a", "b"] {
                        let a = jv::arr(q.get(k));
                        let g = |i: usize| a.get(i).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
                        jv::set(&mut o, k, jv::nums(&[g(0) + px, g(1) + py, g(2)]));
                    }
                    o
                })
                .collect();
            jv::set(&mut out, "breaks", Value::Array(br));
        }
        jv::set(&mut out, "moves", Value::Array(moves));
        jv::set(
            &mut out,
            "place",
            jv::obj(vec![("n", jv::num(jv::n(pl, "n"))), ("of", jv::unum(of)), ("x", jv::num(px)), ("y", jv::num(py))]),
        );
        if !first {
            jv::set(&mut out, "copy", Value::Bool(true));
            jv::set(&mut out, "warnings", Value::Array(Vec::new()));
            jv::set(&mut out, "info", Value::Object(serde_json::Map::new()));
            jv::del(&mut out, "fixes");
        }
        out
    };
    let mut out = Vec::new();
    if order == "place" {
        for (k, pl) in on.iter().enumerate() {
            for ph in paths {
                if copies(ph) {
                    out.push(copy(ph, pl));
                } else if jv::is_str(ph.get("kind"), "manual") {
                    let mut o = ph.clone();
                    jv::set(
                        &mut o,
                        "place",
                        jv::obj(vec![
                            ("n", jv::num(jv::n(pl, "n"))),
                            ("of", jv::unum(of)),
                            ("x", jv::num(jv::n(pl, "x"))),
                            ("y", jv::num(jv::n(pl, "y"))),
                        ]),
                    );
                    if k > 0 {
                        jv::set(&mut o, "copy", Value::Bool(true));
                    }
                    out.push(o);
                } else if k == 0 {
                    out.push(ph.clone());
                }
            }
        }
    } else {
        for ph in paths {
            if copies(ph) {
                for pl in &on {
                    out.push(copy(ph, pl));
                }
            } else {
                out.push(ph.clone());
            }
        }
    }
    out
}

/// `placeProblems(box, stock, places)`: the boxes the part takes at the places that are on → `(outside place numbers,
/// overlap)`.
pub fn place_problems(bx: &Value, stock: &Value, places: &[Value]) -> (Vec<f64>, bool) {
    let on: Vec<&Value> = places.iter().filter(|p| jv::truthy(p.get("on"))).collect();
    let e = 1e-6;
    let m = |v: &Value, k: &str, i: usize| jv::arr(v.get(k)).get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    let outside: Vec<f64> = on
        .iter()
        .filter(|p| {
            let (px, py) = (jv::n(p, "x"), jv::n(p, "y"));
            m(bx, "min", 0) + px < m(stock, "min", 0) - e
                || m(bx, "max", 0) + px > m(stock, "max", 0) + e
                || m(bx, "min", 1) + py < m(stock, "min", 1) - e
                || m(bx, "max", 1) + py > m(stock, "max", 1) + e
        })
        .map(|p| jv::n(p, "n"))
        .collect();
    let w = m(bx, "max", 0) - m(bx, "min", 0);
    let h = m(bx, "max", 1) - m(bx, "min", 1);
    let mut overlap = false;
    'o: for i in 0..on.len() {
        for j in (i + 1)..on.len() {
            if (jv::n(on[i], "x") - jv::n(on[j], "x")).abs() < w - e && (jv::n(on[i], "y") - jv::n(on[j], "y")).abs() < h - e {
                overlap = true;
                break 'o;
            }
        }
    }
    (outside, overlap)
}

/// `placedModel(model)`: the model the stock simulation of every place uses: the grown stock (`stock` = the model's
/// `plate`, `box` = the part's box over every place that is on). Its `heightAt` is [`placed_height_at`].
pub fn placed_model(model: &Value) -> Value {
    let on: Vec<&Value> = jv::arr(model.get("places")).iter().filter(|p| jv::truthy(p.get("on"))).collect();
    let bx = model.get("box").cloned().unwrap_or(Value::Null);
    let g = |k: &str, i: usize| jv::arr(bx.get(k)).get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    let xs = on.iter().map(|p| jv::n(p, "x"));
    let ys = on.iter().map(|p| jv::n(p, "y"));
    let (xmin, xmax) = (js::min_of(xs.clone()), js::max_of(xs));
    let (ymin, ymax) = (js::min_of(ys.clone()), js::max_of(ys));
    let big = jv::obj(vec![
        ("min", jv::nums(&[g("min", 0) + xmin, g("min", 1) + ymin, g("min", 2)])),
        ("max", jv::nums(&[g("max", 0) + xmax, g("max", 1) + ymax, g("max", 2)])),
    ]);
    let mut out = model.clone();
    jv::set(&mut out, "stock", model.get("plate").cloned().unwrap_or(Value::Null));
    jv::set(&mut out, "box", big);
    out
}

/// `placedModel(model).heightAt(x, y)`: the part's height taken at every place that is on (−∞ outside the part's box
/// at all of them); `model` is the model given to [`placed_model`] (its own `box` and `places`), `height_at` its own
/// `heightAt`.
pub fn placed_height_at(model: &Value, height_at: &dyn Fn(f64, f64) -> f64, x: f64, y: f64) -> f64 {
    let bx = model.get("box").cloned().unwrap_or(Value::Null);
    let g = |k: &str, i: usize| jv::arr(bx.get(k)).get(i).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
    let mut m = f64::NEG_INFINITY;
    for p in jv::arr(model.get("places")).iter().filter(|p| jv::truthy(p.get("on"))) {
        let (u, v) = (x - jv::n(p, "x"), y - jv::n(p, "y"));
        if u < g("min", 0) - 1e-6 || u > g("max", 0) + 1e-6 || v < g("min", 1) - 1e-6 || v > g("max", 1) + 1e-6 {
            continue;
        }
        let z = height_at(u, v);
        if z > m {
            m = z;
        }
    }
    m
}

/// `placedCell(stock, one)`: the simulation's grid cell for the grown stock: one part's cell where that stays within
/// the cell budget, coarser where not.
pub fn placed_cell(stock: &Value, one: f64) -> f64 {
    let g = |k: &str, i: usize| jv::arr(stock.get(k)).get(i).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
    let w = g("max", 0) - g("min", 0);
    let h = g("max", 1) - g("min", 1);
    js::max(one, js::sqrt((w * h) / PATTERN_LIMITS.3))
}
