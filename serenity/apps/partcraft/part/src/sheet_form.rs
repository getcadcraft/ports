//! sheet-form.js — formed shapes in a sheet metal wall (DOM-free; mesh kernel): the shape data and the reader's number
//! checks. Slice PAR-009 ports the top of the module that `sheetmetal.js` reads (`FORM_SHAPES`, `TURNS`, `OWN_POINTS`,
//! `DRAW`, `slitWidth`, `LEAN`, `FORM_MAX`, `formDefaults`, `ownLoopsOk`, `formNumbersOk`). Still open after PAR-011:
//! the shape geometry (`simpleLoop`, `prePunch`, `formFootprint`, `formSizeProblem`, `formTools`, `circleSegs`,
//! `slitRuns`, `leanSolid`) and the `sheetform` installer (see `docs/gaps.md`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel;
use crate::spline::P2;
use crate::vec::V3;
use cc_manifold::{CrossSection, FillRule, JoinType, Manifold};
use serde_json::Value;

/// `FORM_SHAPES` (0.16 adds knockout, lance, flange, own).
pub const FORM_SHAPES: [&str; 8] = ["dimple", "louver", "bridge", "emboss", "knockout", "lance", "flange", "own"];
/// `TURNS`: the shapes that turn about their middle by `angle`.
pub const TURNS: [&str; 4] = ["louver", "bridge", "lance", "own"];
/// `OWN_POINTS`: points in the outline of a shape of your own.
pub const OWN_POINTS: usize = 400;
/// `DRAW`: the rule for the pre-punch hole of a flanged hole.
pub const DRAW: f64 = 2.0;
/// `LEAN`: how far the leaning sides run in across the wall for each unit of height.
pub const LEAN: f64 = 0.7;
/// `FORM_MAX`: points in one feature.
pub const FORM_MAX: usize = 200;

/// `slitWidth(th)`.
pub fn slit_width(th: f64) -> f64 {
    js::max(0.02, 0.05 * th)
}

/// `formDefaults(shape, th)`: the defaults of a formed shape.
pub fn form_defaults(shape: &str, th: f64) -> Value {
    let mut o = jv::obj(vec![
        ("shape", shape.into()),
        ("diameter", jv::num(8.0)),
        ("depth", jv::num(1.5)),
        ("top", jv::num(4.0)),
        ("length", jv::num(20.0)),
        ("width", jv::num(4.0)),
        ("height", jv::num(3.0)),
        ("angle", jv::num(0.0)),
        ("flip", false.into()),
    ]);
    if shape == "louver" || shape == "bridge" {
        jv::set(&mut o, "height", jv::num(js::max(3.0, js::fixed_num(3.0 * th, 3))));
    }
    if shape == "knockout" {
        jv::set(&mut o, "diameter", jv::num(20.0));
        jv::set(&mut o, "tabs", jv::num(2.0));
        jv::set(&mut o, "tabWidth", jv::num(2.0));
        jv::set(&mut o, "offset", jv::num(js::fixed_num(0.5 * th, 4)));
    }
    if shape == "lance" {
        jv::set(&mut o, "length", jv::num(12.0));
        jv::set(&mut o, "width", jv::num(5.0));
        jv::set(&mut o, "height", jv::num(2.0));
    }
    if shape == "flange" {
        jv::set(&mut o, "diameter", jv::num(6.0));
        jv::set(&mut o, "height", jv::num(2.0));
    }
    if shape == "own" {
        jv::set(&mut o, "outline", Value::Null);
        jv::set(&mut o, "form", "".into());
        jv::set(&mut o, "loops", Value::Array(Vec::new()));
        jv::set(&mut o, "depth", jv::num(1.5));
        jv::set(&mut o, "lean", jv::num(30.0));
        jv::set(&mut o, "open", false.into());
    }
    o
}

fn finite(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x >= lo && x <= hi)
}

/// `ownLoopsOk(loops)`: at most one loop of 3 to 400 finite points, or empty.
pub fn own_loops_ok(loops: Option<&Value>) -> bool {
    let Some(a) = loops.and_then(Value::as_array) else { return false };
    if a.len() > 1 {
        return false;
    }
    a.iter().all(|l| {
        let Some(pts) = l.as_array() else { return false };
        (3..=OWN_POINTS).contains(&pts.len())
            && pts.iter().all(|p| p.as_array().is_some_and(|q| q.len() == 2 && finite(q.first(), -1e5, 1e5) && finite(q.get(1), -1e5, 1e5)))
    })
}

/// `formNumbersOk(f)`: true when the numbers of a form read from a file are in range.
pub fn form_numbers_ok(f: &Value) -> bool {
    let shape = jv::s(f, "shape");
    if shape == "knockout" {
        let tabs = f.get("tabs").and_then(Value::as_f64);
        let ok = tabs.is_some_and(|x| x.is_finite() && x.fract() == 0.0 && (1.0..=6.0).contains(&x))
            && finite(f.get("tabWidth"), 0.1, 1000.0)
            && finite(f.get("offset"), 0.01, 1000.0);
        if !ok {
            return false;
        }
    }
    if shape == "own" {
        let outline_ok = match f.get("outline") {
            Some(Value::Null) | Some(Value::String(_)) => true,
            _ => false,
        };
        let form_ok = f.get("form").and_then(Value::as_str).is_some_and(|s| js::len16(s) <= 40);
        let ok = finite(f.get("lean"), 5.0, 60.0)
            && f.get("open").is_some_and(Value::is_boolean)
            && own_loops_ok(f.get("loops"))
            && outline_ok
            && form_ok;
        if !ok {
            return false;
        }
    }
    FORM_SHAPES.contains(&shape)
        && finite(f.get("diameter"), 0.1, 1000.0)
        && finite(f.get("depth"), 0.01, 1000.0)
        && finite(f.get("top"), 0.0, 1000.0)
        && finite(f.get("length"), 0.1, 1000.0)
        && finite(f.get("width"), 0.1, 1000.0)
        && finite(f.get("height"), 0.01, 1000.0)
        && finite(f.get("angle"), -360.0, 360.0)
}

// ---------------------------------------------------------------- 0.16 / 0.17 (FP19): the shape geometry

/// `FORM_SHAPES` of 0.17: the eight above and `body` (MW.1676, a form from a body).
pub const FORM_SHAPES_017: [&str; 9] = ["dimple", "louver", "bridge", "emboss", "knockout", "lance", "flange", "own", "body"];
/// `TURNS` of 0.17: the shapes that turn about their middle by `angle`.
pub const TURNS_017: [&str; 5] = ["louver", "bridge", "lance", "own", "body"];

/// `bendPlaceDefaults()`: what a shape pressed across a bend carries besides its own numbers.
pub fn bend_place_defaults() -> Value {
    jv::obj(vec![
        ("place", "bend".into()),
        ("bend", Value::Null),
        ("from", jv::num(10.0)),
        ("across", jv::num(0.0)),
        ("count", jv::num(1.0)),
        ("spacing", "even".into()),
    ])
}

/// `formDefaults(shape, th)` of 0.17: [`form_defaults`] and, for `body`, `punch` and `form`.
pub fn form_defaults_017(shape: &str, th: f64) -> Value {
    let mut o = form_defaults(shape, th);
    if shape == "body" {
        jv::set(&mut o, "punch", Value::Null);
        jv::set(&mut o, "form", "".into());
    }
    o
}

/// `formNumbersOk(f)` of 0.17: [`form_numbers_ok`] with the `body` shape and its punch.
pub fn form_numbers_ok_017(f: &Value) -> bool {
    let shape = jv::s(f, "shape");
    if shape == "body" {
        let form_ok = f.get("form").and_then(Value::as_str).is_some_and(|s| js::len16(s) <= 40);
        if !(crate::sheet_punch::punch_numbers_ok(f.get("punch").unwrap_or(&Value::Null)) && form_ok) {
            return false;
        }
        return finite(f.get("diameter"), 0.1, 1000.0)
            && finite(f.get("depth"), 0.01, 1000.0)
            && finite(f.get("top"), 0.0, 1000.0)
            && finite(f.get("length"), 0.1, 1000.0)
            && finite(f.get("width"), 0.1, 1000.0)
            && finite(f.get("height"), 0.01, 1000.0)
            && finite(f.get("angle"), -360.0, 360.0);
    }
    form_numbers_ok(f)
}

fn area2(l: &[P2]) -> f64 {
    l.iter().enumerate().fold(0.0, |s, (i, p)| s + (p[0] * l[(i + 1) % l.len()][1] - l[(i + 1) % l.len()][0] * p[1])) / 2.0
}

/// `simpleLoop(loop)`: the loop counter-clockwise, or none when it is not a simple polygon (it crosses itself).
pub fn simple_loop(lp: &[P2]) -> Option<Vec<P2>> {
    let l: Vec<P2> = lp
        .iter()
        .enumerate()
        .filter(|(i, p)| js::hypot2(p[0] - lp[(i + 1) % lp.len()][0], p[1] - lp[(i + 1) % lp.len()][1]) > 1e-9)
        .map(|(_, p)| *p)
        .collect();
    if l.len() < 3 {
        return None;
    }
    let cross = |a: P2, b: P2, c: P2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let n = l.len();
    for i in 0..n {
        for j in (i + 1)..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let (a, b, c, d) = (l[i], l[(i + 1) % n], l[j], l[(j + 1) % n]);
            let (d1, d2, d3, d4) = (cross(a, b, c), cross(a, b, d), cross(c, d, a), cross(c, d, b));
            if ((d1 > 1e-12 && d2 < -1e-12) || (d1 < -1e-12 && d2 > 1e-12)) && ((d3 > 1e-12 && d4 < -1e-12) || (d3 < -1e-12 && d4 > 1e-12))
            {
                return None;
            }
        }
    }
    if area2(&l) < 0.0 {
        let mut r = l;
        r.reverse();
        Some(r)
    } else {
        Some(l)
    }
}

/// `prePunch(r, h, th)`: the pre-punch radius of a flanged hole (finished radius r, collar height h, thickness th): our
/// volume rule.
pub fn pre_punch(r: f64, h: f64, th: f64) -> f64 {
    js::sqrt(js::max(0.0, r * r - (2.0 * r + th) * h / DRAW))
}

fn loop_of(v: Option<&Value>) -> Option<Vec<P2>> {
    let a = v.and_then(Value::as_array)?;
    Some(
        a.iter()
            .map(|p| {
                let q = jv::arr(Some(p));
                [
                    q.first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
                    q.get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
                ]
            })
            .collect(),
    )
}

/// `ownLoop(f)`: the loop of a shape of your own, counter-clockwise, or none.
pub fn own_loop(f: &Value) -> Option<Vec<P2>> {
    let first = jv::arr(f.get("loops")).first().filter(|l| jv::truthy(Some(l)))?;
    simple_loop(&loop_of(Some(first))?)
}

fn n4(v: f64) -> F {
    F::N(js::fixed_num(v, 4))
}

/// `formSizeProblem(f, th)`: the words that refuse a size against the sheet thickness `th`, or none when the size is
/// fine.
pub fn form_size_problem(f: &Value, th: f64) -> Option<String> {
    let g = |k: &str| jv::n(f, k);
    let shape = jv::s(f, "shape");
    let e = |key: &str, vars: &[(&str, F)]| Some(t(key, vars));
    match shape {
        "body" => f
            .get("punch")
            .and_then(crate::sheet_punch::Punch::from_json)
            .and_then(|p| crate::sheet_punch::punch_problem(&p, th))
            .or_else(|| {
                if jv::truthy(f.get("punch")) { None } else { Some(crate::sheet_form_words::form_words("sheet.form.err.body_none", &[])) }
            }),
        "dimple" | "emboss" => {
            if g("diameter") < 2.0 * th {
                return e("sheet.form.err.diameter", &[("min", n4(2.0 * th))]);
            }
            if g("depth") < 0.25 * th {
                return e("sheet.form.err.shallow", &[("min", n4(0.25 * th))]);
            }
            if g("depth") > g("diameter") / 2.0 + 1e-9 {
                return e("sheet.form.err.deep", &[("max", n4(g("diameter") / 2.0))]);
            }
            if shape == "emboss" {
                let run = (g("diameter") - g("top")) / 2.0;
                if g("top") < 0.0 || run < 0.2 * g("depth") {
                    return e("sheet.form.err.top", &[("max", n4(g("diameter") - 0.4 * g("depth")))]);
                }
            }
            None
        }
        "louver" | "bridge" => {
            if g("height") < 1.25 * th {
                return e("sheet.form.err.low", &[("min", n4(1.25 * th))]);
            }
            if g("width") < 2.0 * th {
                return e("sheet.form.err.narrow", &[("min", n4(2.0 * th))]);
            }
            if shape == "louver" && g("width") - LEAN * g("height") < 0.25 * th {
                return e("sheet.form.err.tall", &[("max", n4((g("width") - 0.25 * th) / LEAN))]);
            }
            if g("length") - 2.0 * LEAN * g("height") < th {
                return e("sheet.form.err.short", &[("min", n4(2.0 * LEAN * g("height") + th))]);
            }
            None
        }
        "knockout" => {
            let r = g("diameter") / 2.0;
            if g("diameter") < 4.0 * th {
                return e("sheet.form.err.ko_small", &[("min", n4(4.0 * th))]);
            }
            if g("offset") > 0.9 * th + 1e-9 {
                return e("sheet.form.err.ko_offset", &[("max", n4(0.9 * th))]);
            }
            if g("offset") < 0.1 * th - 1e-9 {
                return e("sheet.form.err.ko_low", &[("min", n4(0.1 * th))]);
            }
            if g("tabWidth") < th {
                return e("sheet.form.err.ko_tab", &[("min", n4(th))]);
            }
            if g("tabs") * (g("tabWidth") + 2.0 * slit_width(th)) > 0.75 * 2.0 * core::f64::consts::PI * r {
                return e(
                    "sheet.form.err.ko_tabs",
                    &[("max", n4(0.75 * 2.0 * core::f64::consts::PI * r / g("tabs") - 2.0 * slit_width(th)))],
                );
            }
            None
        }
        "lance" => {
            if g("width") < 2.0 * th {
                return e("sheet.form.err.narrow", &[("min", n4(2.0 * th))]);
            }
            if g("length") < 3.0 * th {
                return e("sheet.form.err.lance_short", &[("min", n4(3.0 * th))]);
            }
            if g("height") < 1.25 * th {
                return e("sheet.form.err.low", &[("min", n4(1.25 * th))]);
            }
            if g("height") > g("length") / 2.0 + 1e-9 {
                return e("sheet.form.err.lance_tall", &[("max", n4(g("length") / 2.0))]);
            }
            None
        }
        "flange" => {
            let r = g("diameter") / 2.0;
            if g("diameter") < 2.0 * th {
                return e("sheet.form.err.fl_small", &[("min", n4(2.0 * th))]);
            }
            if g("height") < th {
                return e("sheet.form.err.fl_low", &[("min", n4(th))]);
            }
            let hmax = DRAW * (r * r - js::pow(0.25 * th, 2.0)) / (2.0 * r + th);
            if g("height") > hmax + 1e-9 {
                return e("sheet.form.err.fl_tall", &[("max", n4(hmax))]);
            }
            None
        }
        "own" => {
            let l = own_loop(f);
            let has_first = jv::arr(f.get("loops")).first().is_some_and(|l| jv::truthy(Some(l)));
            if !has_first {
                return e("sheet.form.err.own_none", &[]);
            }
            let Some(l) = l else { return e("sheet.form.err.own_cross", &[]) };
            if g("depth") < 0.25 * th {
                return e("sheet.form.err.shallow", &[("min", n4(0.25 * th))]);
            }
            let xs: Vec<f64> = l.iter().map(|p| p[0]).collect();
            let ys: Vec<f64> = l.iter().map(|p| p[1]).collect();
            let wx = js::max_of(xs.iter().copied()) - js::min_of(xs.iter().copied());
            let wy = js::max_of(ys.iter().copied()) - js::min_of(ys.iter().copied());
            if js::min(wx, wy) < 2.0 * th {
                return e("sheet.form.err.own_small", &[("min", n4(2.0 * th))]);
            }
            None
        }
        _ => e("sheet.form.err.shape", &[]),
    }
}

fn rot(p: P2, c: P2, a: f64) -> P2 {
    [c[0] + p[0] * js::cos(a) - p[1] * js::sin(a), c[1] + p[0] * js::sin(a) + p[1] * js::cos(a)]
}

/// `circleSegs(res)`: the number of sides of a round shape.
pub fn circle_segs(res: f64) -> f64 {
    js::max(24.0, js::min(96.0, js::round(if jv::truthy(Some(&jv::num(res))) { res } else { 64.0 })))
}

/// `circLoop(c, R, n)`.
pub fn circ_loop(c: P2, r: f64, n: f64) -> Vec<P2> {
    (0..js::usize_of(js::i64_of(n)))
        .map(|k| {
            [c[0] + r * js::cos(2.0 * core::f64::consts::PI * js::f(k) / n), c[1] + r * js::sin(2.0 * core::f64::consts::PI * js::f(k) / n)]
        })
        .collect()
}

/// `tabAngles(f)`: the angles of a knockout's tabs.
pub fn tab_angles(f: &Value) -> Vec<f64> {
    let tabs = jv::n(f, "tabs");
    (0..js::usize_of(js::i64_of(tabs))).map(|k| 2.0 * core::f64::consts::PI * js::f(k) / tabs).collect()
}

/// `koSides(res)`: a knockout's circle is cut in this many sides (the tab edges snap to them).
pub fn ko_sides(res: f64) -> f64 {
    js::min(192.0, 2.0 * circle_segs(res))
}

/// `slitRuns(f, n)`: the runs of sides `[first, last)` of a knockout's circle that the slit follows (between its tabs).
pub fn slit_runs(f: &Value, n: f64) -> Vec<[f64; 2]> {
    let r = jv::n(f, "diameter") / 2.0;
    let step = 2.0 * core::f64::consts::PI / n;
    let ha = (jv::n(f, "tabWidth") / 2.0) / r;
    let a = tab_angles(f);
    a.iter()
        .enumerate()
        .map(|(k, t0)| {
            let next = if k + 1 < a.len() { a[k + 1] } else { a[0] + 2.0 * core::f64::consts::PI };
            [((t0 + ha) / step - 1e-9).ceil(), ((next - ha) / step + 1e-9).floor()]
        })
        .filter(|[k0, k1]| k1 > k0)
        .collect()
}

fn pts_json(l: &[P2]) -> Value {
    Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())
}
fn segs_json(l: &[[P2; 2]]) -> Value {
    Value::Array(l.iter().map(|s| Value::Array(vec![jv::pt2(s[0]), jv::pt2(s[1])])).collect())
}

/// `formFootprint(f, c, res, th)`: the footprint of a form with its middle at `c` (the wall's own 2-D coordinates):
/// `{ loop (counter-clockwise), circle: {c, r} | null, reach, ... }` and, as the shape needs them, `cuts`, `marks`,
/// `hole`, `tabs`, `fill`.
pub fn form_footprint(f: &Value, c: P2, res: f64, th: f64) -> Value {
    let shape = jv::s(f, "shape");
    let a = (if TURNS_017.contains(&shape) { jv::n(f, "angle") } else { 0.0 }) * core::f64::consts::PI / 180.0;
    let r2 = |p: P2| rot(p, c, a);
    let circle = |r: f64| jv::obj(vec![("c", jv::pt2(c)), ("r", jv::num(r))]);
    let tau = 2.0 * core::f64::consts::PI;
    if shape == "dimple" || shape == "emboss" {
        let r = jv::n(f, "diameter") / 2.0;
        let n = circle_segs(res);
        return jv::obj(vec![("loop", pts_json(&circ_loop(c, r, n))), ("circle", circle(r)), ("reach", jv::num(r))]);
    }
    if shape == "knockout" {
        let r = jv::n(f, "diameter") / 2.0;
        let n = ko_sides(res);
        let k = js::min(2.0 * th, r / 4.0);
        let rd = r - slit_width(th);
        let p = |rr: f64, i: f64| [c[0] + rr * js::cos(tau * i / n), c[1] + rr * js::sin(tau * i / n)];
        let mut fill: Vec<[P2; 3]> = Vec::new();
        for i in 0..js::usize_of(js::i64_of(n)) {
            let i = js::f(i);
            fill.push([c, p(rd, i), p(rd, i + 1.0)]);
        }
        for [k0, k1] in slit_runs(f, n) {
            let mut i = k0;
            while i < k1 {
                fill.push([p(rd, i), p(r, i), p(r, i + 1.0)]);
                fill.push([p(rd, i), p(r, i + 1.0), p(rd, i + 1.0)]);
                i += 1.0;
            }
        }
        let angles = tab_angles(f);
        let tabs: Vec<P2> = angles.iter().map(|q| [c[0] + r * js::cos(*q), c[1] + r * js::sin(*q)]).collect();
        let marks: Vec<[P2; 2]> = angles
            .iter()
            .map(|q| [[c[0] + (r - k) * js::cos(*q), c[1] + (r - k) * js::sin(*q)], [c[0] + r * js::cos(*q), c[1] + r * js::sin(*q)]])
            .collect();
        return jv::obj(vec![
            ("loop", pts_json(&circ_loop(c, r, n))),
            ("circle", circle(r)),
            ("reach", jv::num(r)),
            ("tabs", pts_json(&tabs)),
            ("fill", Value::Array(fill.iter().map(|t| pts_json(t)).collect())),
            ("marks", segs_json(&marks)),
        ]);
    }
    if shape == "flange" {
        let r = jv::n(f, "diameter") / 2.0;
        let n = circle_segs(res);
        let ro = r + 2.0 * th;
        let r0 = pre_punch(r, jv::n(f, "height"), th);
        return jv::obj(vec![
            ("loop", pts_json(&circ_loop(c, ro, n))),
            ("circle", circle(r)),
            ("reach", jv::num(ro)),
            ("hole", circle(r0)),
        ]);
    }
    if shape == "lance" {
        let l = jv::n(f, "length") / 2.0;
        let hw = jv::n(f, "width") / 2.0;
        let w = slit_width(th);
        let lp: Vec<P2> = [[-l, -hw - w], [l + w, -hw - w], [l + w, hw + w], [-l, hw + w]].iter().map(|p| r2(*p)).collect();
        let p = |x: f64, y: f64| r2([x, y]);
        return jv::obj(vec![
            ("loop", pts_json(&lp)),
            ("circle", Value::Null),
            ("reach", jv::num(js::hypot2(l + w, hw + w))),
            ("cuts", segs_json(&[[p(-l, -hw), p(l, -hw)], [p(l, -hw), p(l, hw)], [p(l, hw), p(-l, hw)]])),
            ("marks", segs_json(&[[p(-l, -hw), p(-l, hw)]])),
        ]);
    }
    if shape == "body" {
        use crate::sheet_punch as pu;
        let local = f.get("punch").and_then(pu::Punch::from_json).map(|p| pu::punch_local(&p));
        let (l, lc): (Vec<P2>, Option<pu::PunchLocal>) = match local {
            Some(Ok(lc)) => (pu::punch_outline(&lc), Some(lc)),
            _ => (vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], None),
        };
        let reach = js::max_of(l.iter().map(|p| js::hypot2(p[0], p[1])));
        let mut o = jv::obj(vec![
            ("loop", pts_json(&l.iter().map(|p| r2(*p)).collect::<Vec<_>>())),
            ("circle", Value::Null),
            ("reach", jv::num(reach)),
        ]);
        if let Some(lc) = lc.filter(|lc| !lc.through.is_empty()) {
            let cuts: Vec<[P2; 2]> = pu::punch_cuts(&lc).iter().map(|s| [r2(s[0]), r2(s[1])]).collect();
            jv::set(&mut o, "cuts", segs_json(&cuts));
        }
        return o;
    }
    if shape == "own" {
        let l = own_loop(f).unwrap_or_else(|| vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
        let reach = js::max_of(l.iter().map(|p| js::hypot2(p[0], p[1])));
        return jv::obj(vec![
            ("loop", pts_json(&l.iter().map(|p| r2(*p)).collect::<Vec<_>>())),
            ("circle", Value::Null),
            ("reach", jv::num(reach)),
        ]);
    }
    let hl = jv::n(f, "length") / 2.0;
    let hw = jv::n(f, "width") / 2.0;
    let lp: Vec<P2> = [[-hl, -hw], [hl, -hw], [hl, hw], [-hl, hw]].iter().map(|p| r2(*p)).collect();
    jv::obj(vec![("loop", pts_json(&lp)), ("circle", Value::Null), ("reach", jv::num(js::hypot2(hl, hw)))])
}

fn is_convex(l: &[P2]) -> bool {
    let mut s = 0.0;
    for i in 0..l.len() {
        let (a, b, c) = (l[i], l[(i + 1) % l.len()], l[(i + 2) % l.len()]);
        let z = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if z.abs() < 1e-12 {
            continue;
        }
        if s != 0.0 && js::sign(z) != s {
            return false;
        }
        s = js::sign(z);
    }
    true
}

/// `leanSolid(M, T, loop, z0, z1, foot, tanL, grow, res)`: a leaning-sided solid over a loop: the cross-section at height
/// z is the loop moved by `grow` less (z - foot) × tanL (inward when positive). Convex loops give an exact frustum (a
/// hull); others are built in thin steps. Fails with the words when the top is empty or splits.
#[allow(clippy::too_many_arguments)]
pub fn lean_solid(lp: &[P2], z0: f64, z1: f64, foot: f64, tan_l: f64, grow: f64, res: f64) -> Result<Manifold, String> {
    let seg = js::max(16.0, (if jv::truthy(Some(&jv::num(res))) { res } else { 64.0 }) / 2.0);
    let at = |z: f64| {
        CrossSection::new(&[lp.to_vec()], FillRule::Positive).offset(grow - (z - foot) * tan_l, JoinType::Round, 2.0, kernel::js_int(seg))
    };
    let top = at(z1);
    let bot = at(z0);
    if !(top.area() > 1e-9) || top.decompose().len() != 1 {
        return Err(t("sheet.form.err.own_split", &[]));
    }
    let ring = |cs: &CrossSection, z: f64| -> Vec<V3> { cs.to_polygons().into_iter().flatten().map(|p| [p[0], p[1], z]).collect() };
    if is_convex(lp) {
        let mut pts = ring(&bot, z0);
        pts.extend(ring(&top, z1));
        return Ok(Manifold::hull_points(&pts));
    }
    let n = 10.0;
    let mut parts: Vec<Manifold> = Vec::new();
    for i in 0..10 {
        let i = js::f(i);
        let za = z0 + (z1 - z0) * i / n;
        let zb = z0 + (z1 - z0) * (i + 1.0) / n;
        let cs = at((za + zb) / 2.0);
        parts.push(kernel::cs_extrude(&cs, zb - za, 0, 0.0, [1.0, 1.0]).translate([0.0, 0.0, za]));
    }
    Ok(Manifold::union(&parts))
}

/// The tools of a form in its own frame: `add` and `cut`, and (as the shape has them) `slit` and `cut2`.
#[derive(Debug)]
pub struct FormTools {
    pub add: Manifold,
    pub cut: Manifold,
    pub slit: Option<Manifold>,
    pub cut2: Option<Manifold>,
}

/// `formTools(M, T, f, th, res, lift)`: the two tools of a form in its own frame (x along the length, y across; the
/// footprint's middle at the origin; the wall fills z = 0 … th).
pub fn form_tools(f: &Value, th: f64, res: f64, lift: f64) -> Result<FormTools, String> {
    let g = |k: &str| jv::n(f, k);
    let shape = jv::s(f, "shape");
    let eps = 0.25 * th;
    let h = if shape == "louver" || shape == "bridge" { g("height") } else { g("depth") };
    let up = |m: Manifold, z: f64| m.translate([0.0, 0.0, z]);
    let cs = |polys: &[Vec<P2>]| CrossSection::new(polys, FillRule::Positive);
    let pair = |make: &dyn Fn(f64, f64) -> Manifold| FormTools { add: make(th, th - eps), cut: make(0.0, -eps), slit: None, cut2: None };
    if shape == "body" {
        use crate::sheet_punch as pu;
        let p = f
            .get("punch")
            .and_then(pu::Punch::from_json)
            .ok_or_else(|| crate::sheet_form_words::form_words("sheet.form.err.body_none", &[]))?;
        let l = pu::punch_local(&p)?;
        let t = pu::punch_tools(&l, th, res)?;
        return Ok(FormTools { add: t.add, cut: t.cut, slit: None, cut2: None });
    }
    let tau = 2.0 * core::f64::consts::PI;
    if shape == "knockout" {
        let w = slit_width(th);
        let n = ko_sides(res);
        let r = g("diameter") / 2.0;
        let rd = r - w;
        let o = g("offset");
        let ni = kernel::js_int(n);
        let disc = |z0: f64| up(Manifold::cylinder(eps + o, rd, rd, ni, false), z0);
        let polys: Vec<Vec<P2>> = slit_runs(f, n)
            .iter()
            .map(|[k0, k1]| {
                let (mut out, mut inn): (Vec<P2>, Vec<P2>) = (Vec::new(), Vec::new());
                let mut i = *k0;
                while i <= *k1 {
                    let q = tau * i / n;
                    out.push([r * js::cos(q), r * js::sin(q)]);
                    inn.push([rd * js::cos(q), rd * js::sin(q)]);
                    i += 1.0;
                }
                inn.reverse();
                out.extend(inn);
                out
            })
            .collect();
        let slit = up(kernel::cs_extrude(&cs(&polys), th + 2.0 * eps, 0, 0.0, [1.0, 1.0]), -eps);
        return Ok(FormTools { add: disc(th - eps), cut: disc(-eps), slit: Some(slit), cut2: None });
    }
    if shape == "lance" {
        let l = g("length") / 2.0;
        let hw = g("width") / 2.0;
        let hh = g("height");
        let w = slit_width(th);
        let a = 0.25 * w;
        let wedge = |zb: f64, zt0: f64| {
            Manifold::hull_points(&[
                [-l, -hw, zb],
                [l, -hw, zb],
                [l, hw, zb],
                [-l, hw, zb],
                [-l, -hw, zt0],
                [l, -hw, zt0 + hh],
                [l, hw, zt0 + hh],
                [-l, hw, zt0],
            ])
        };
        let u = vec![
            [-l, -hw - w],
            [l + w, -hw - w],
            [l + w, hw + w],
            [-l, hw + w],
            [-l, hw - a],
            [l - a, hw - a],
            [l - a, -hw + a],
            [-l, -hw + a],
        ];
        let extra = if lift != 0.0 { hh + lift } else { 0.0 };
        let slit = up(kernel::cs_extrude(&cs(&[u]), th + 2.0 * eps + extra, 0, 0.0, [1.0, 1.0]), -eps);
        return Ok(FormTools { add: wedge(th - eps, th + lift), cut: wedge(-eps, lift), slit: Some(slit), cut2: None });
    }
    if shape == "flange" {
        let r = g("diameter") / 2.0;
        let n = circle_segs(res);
        let hh = g("height");
        let rf = th;
        let e = 0.1 * th;
        let arc: Vec<P2> = (0..9)
            .map(|i| {
                let q = -core::f64::consts::PI / 2.0 - (core::f64::consts::PI / 2.0) * js::f(i) / 8.0;
                [r + th + rf + rf * js::cos(q), th + rf + rf * js::sin(q)]
            })
            .collect();
        let mut poly: Vec<P2> = vec![[r - e, th - eps], [r + th + rf, th - eps]];
        poly.extend(arc);
        poly.push([r + th, th + hh]);
        poly.push([r - e, th + hh]);
        let add = kernel::cs_revolve(&cs(&[poly]), n, 360.0);
        let cut = up(Manifold::cylinder(th + hh + 2.0 * eps, r, r, kernel::js_int(n), false), -eps);
        return Ok(FormTools { add, cut, slit: None, cut2: None });
    }
    if shape == "own" {
        let l = own_loop(f).ok_or_else(|| t("sheet.form.err.own_cross", &[]))?;
        let lean = g("lean");
        let tn = js::tan(lean * core::f64::consts::PI / 180.0);
        let d = g("depth");
        let rim = th / js::cos(lean * core::f64::consts::PI / 180.0);
        let add = lean_solid(&l, th - eps, th + d, th, tn, 0.0, res)?;
        let cut = lean_solid(&l, -eps, 0.0 + d, 0.0, tn, 0.0, res)?;
        let cut2 = if jv::is_true(f.get("open")) { Some(lean_solid(&l, -eps, th + d + eps, th, tn, -rim, res)?) } else { None };
        return Ok(FormTools { add, cut, slit: None, cut2 });
    }
    if shape == "dimple" || shape == "emboss" {
        let r = g("diameter") / 2.0;
        let n = circle_segs(res);
        let d = g("depth");
        let (prof, lean): (Vec<P2>, f64);
        if shape == "dimple" {
            let rho = (r * r + d * d) / (2.0 * d);
            let steps = 14.0;
            let mut pr: Vec<P2> = Vec::new();
            let mut i = 14i32;
            while i >= 0 {
                let rr = r * f64::from(i) / steps;
                pr.push([rr, if f64::from(i) == steps { 0.0 } else { js::sqrt(js::max(0.0, rho * rho - rr * rr)) - (rho - d) }]);
                i -= 1;
            }
            prof = pr;
            lean = (rho - d) / r;
        } else {
            let top = g("top");
            let mut pr: Vec<P2> = vec![[r, 0.0], [top / 2.0, d]];
            if top > 0.0 {
                pr.push([0.0, d]);
            } else {
                pr[1] = [0.0, d];
            }
            prof = pr;
            lean = (r - top / 2.0) / d;
        }
        return Ok(pair(&|foot: f64, low: f64| {
            let dz = foot - low;
            let mut poly: Vec<P2> = vec![[0.0, low], [r + lean * dz, low]];
            poly.extend(prof.iter().map(|[rr, z]| [*rr, foot + z]));
            kernel::cs_revolve(&cs(&[poly]), n, 360.0)
        }));
    }
    let hl = g("length") / 2.0;
    let hw = g("width") / 2.0;
    let k = LEAN;
    let bridge = shape == "bridge";
    Ok(pair(&|foot: f64, low: f64| {
        let dz = foot - low;
        let ring = |x: f64, ylo: f64, yhi: f64, z: f64| -> Vec<V3> { vec![[-x, ylo, z], [x, ylo, z], [x, yhi, z], [-x, yhi, z]] };
        let mut pts = ring(hl + k * dz, if bridge { -hw } else { -hw - k * dz }, hw, low);
        pts.extend(ring(hl - k * h, if bridge { -hw } else { -hw + k * h }, hw, foot + h));
        Manifold::hull_points(&pts)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_defaults_and_checks_match_the_shapes() {
        let d = form_defaults("dimple", 1.0);
        assert_eq!(d.get("diameter").and_then(Value::as_f64), Some(8.0));
        let l = form_defaults("louver", 2.0);
        assert_eq!(l.get("height").and_then(Value::as_f64), Some(6.0));
        let k = form_defaults("knockout", 2.0);
        assert_eq!(k.get("tabs").and_then(Value::as_f64), Some(2.0));
        assert_eq!(k.get("offset").and_then(Value::as_f64), Some(1.0));
        let own = form_defaults("own", 1.0);
        assert!(own.get("loops").and_then(Value::as_array).is_some_and(|a| a.is_empty()));
        assert!(!form_numbers_ok(&jv::obj(vec![("shape", "dimple".into())])));
        let mut f = form_defaults("dimple", 1.0);
        jv::set(&mut f, "diameter", jv::num(8.0));
        assert!(form_numbers_ok(&f));
    }
}
