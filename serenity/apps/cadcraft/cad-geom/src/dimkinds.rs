//! dimkinds.js (0.17.0): the dimension kinds and per-dimension extras added for 1.0 ORS.6: ordinate, arc length and jogged
//! dimensions, and on a dimension the breaks, a linear jog and an inspection frame. A dimension is a JSON object as the
//! file holds it (`kind`, the points `c` `p1` `p2` `loc` as `{ x, y }`, `rot`, `axis`, `brk`, `jogf`, `jogh`, `insp`); the
//! parts a dimension is drawn as are JSON objects (`type` line | arc | text, `role`).
//!
//! The jogged radius is also built by [`crate::dims::dim_geometry`]; [`build_more`] builds all three kinds into a part list
//! the way `buildMore` hands them to its helpers.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::font::advance;
use crate::geom::{FONT_EM, TAU, angle_of, dist, norm_angle, polar};
use crate::jsmath::JsMath;
use cc_cad::js;
use cc_geom::P2;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const MORE_KINDS: [&str; 3] = ["ordinate", "arc", "jogged"];
/// The transverse part of a jogged radius.
pub const JOG_ANGLE: f64 = std::f64::consts::FRAC_PI_4;
/// A linear jog's height, × the text height.
pub const JOG_HEIGHT_FACTOR: f64 = 1.5;
/// A break's width, × the text height (3.75 at the defaults).
pub const BREAK_FACTOR: f64 = 1.5;

fn dot(a: P2, b: P2) -> f64 {
    a.x * b.x + a.y * b.y
}
fn f(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, js::to_number)
}
/// A point `{ x, y }` of a dimension (NaN where it is missing: the JavaScript would throw).
fn pt(e: &Value, k: &str) -> P2 {
    let p = e.get(k);
    P2::new(f(p.and_then(|p| p.get("x"))), f(p.and_then(|p| p.get("y"))))
}
/// The datum's axes of an ordinate dimension: (origin, X axis, Y axis).
pub fn ordinate_axes(e: &Value) -> (P2, P2, P2) {
    let r = if js::truthy(e.get("rot")) { f(e.get("rot")) } else { 0.0 };
    let o = if js::truthy(e.get("c")) { pt(e, "c") } else { P2::new(0.0, 0.0) };
    (o, P2::new(r.jcos(), r.jsin()), P2::new(-r.jsin(), r.jcos()))
}

/// `measureMore(e, h)`: the measured value of the kinds in this file (drawing units); `angular_sweep` is dims.js's: (s, e, sweep).
pub fn measure_more(e: &Value, angular_sweep: &dyn Fn(&Value) -> (f64, f64, f64)) -> f64 {
    match e.get("kind").and_then(Value::as_str) {
        Some("ordinate") => {
            let (o, ux, uy) = ordinate_axes(e);
            let p1 = pt(e, "p1");
            let d = P2::new(p1.x - o.x, p1.y - o.y);
            dot(d, if e.get("axis").and_then(Value::as_str) == Some("y") { uy } else { ux }).abs()
        }
        Some("arc") => dist(pt(e, "c"), pt(e, "p1")) * angular_sweep(e).2,
        Some("jogged") => dist(pt(e, "c"), pt(e, "p1")),
        _ => 0.0,
    }
}

/// `moreUsable(d)`: is this kind's data complete enough to draw (file readers ask before making the object)?
pub fn more_usable(d: &Value) -> bool {
    let ok =
        |k: &str| d.get(k).is_some_and(|p| js::truthy(Some(p)) && js::finite(p.get("x")).is_some() && js::finite(p.get("y")).is_some());
    let far = |a: &str, b: &str| {
        let (a, b) = (pt(d, a), pt(d, b));
        js::hypot(b.x - a.x, b.y - a.y) > 1e-12
    };
    match d.get("kind").and_then(Value::as_str) {
        Some("ordinate") => {
            ok("p1") && ok("loc") && (!js::truthy(d.get("c")) || ok("c")) && {
                let r = d.get("rot").filter(|v| !v.is_null());
                r.is_none_or(|r| r.as_f64().is_some_and(f64::is_finite))
            }
        }
        Some("arc") => ok("c") && ok("p1") && ok("p2") && ok("loc") && far("c", "p1") && far("c", "p2") && far("c", "loc"),
        Some("jogged") => ok("c") && ok("p1") && ok("p2") && ok("loc") && far("c", "p1"),
        _ => false,
    }
}

/// One thing `buildMore` hands to dims.js's helpers, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Line {
        a: P2,
        b: P2,
        role: &'static str,
    },
    Arrow {
        at: P2,
        ang: f64,
        role: &'static str,
    },
    Text {
        at: P2,
        ang: f64,
        ha: &'static str,
        va: &'static str,
    },
    /// pushed on the part list as it is
    Raw(Value),
}

/// What `buildMore` is given by dims.js (`h`).
pub struct BuildHelpers<'a> {
    /// arrowhead size, extension line overshoot and offset, the gap to the text, the text height, the words' width
    pub asz: f64,
    pub exe: f64,
    pub exo: f64,
    pub gap: f64,
    pub txt: f64,
    pub tw: f64,
    /// ORS2.15: fixed extension length from the dimension line (None = the offset rule)
    pub fxl: Option<f64>,
    pub angular_sweep: &'a dyn Fn(&Value) -> (f64, f64, f64),
    pub readable: &'a dyn Fn(f64) -> f64,
}

fn arc_part(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, key: &str, val: Value) -> Part {
    let mut m = Map::new();
    m.insert("type".into(), json!("arc"));
    m.insert("layer".into(), json!("0"));
    m.insert("color".into(), json!(0));
    for (k, v) in [("cx", cx), ("cy", cy), ("r", r), ("a0", a0), ("a1", a1)] {
        m.insert(k.into(), js_num(v));
    }
    m.insert(key.into(), val);
    Part::Raw(Value::Object(m))
}
fn js_num(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}

/// `buildMore(e, h)`: build one of this file's kinds into dims.js's part list.
pub fn build_more(e: &Value, h: &BuildHelpers) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    let (asz, exe, exo, gap, txt, tw) = (h.asz, h.exe, h.exo, h.gap, h.txt, h.tw);
    match e.get("kind").and_then(Value::as_str) {
        Some("ordinate") => {
            let (_, ux, uy) = ordinate_axes(e);
            let y = e.get("axis").and_then(Value::as_str) == Some("y");
            let (along, across) = if y { (ux, uy) } else { (uy, ux) };
            let (fp, loc) = (pt(e, "p1"), pt(e, "loc"));
            let d = P2::new(loc.x - fp.x, loc.y - fp.y);
            let (l, w) = (dot(d, along), dot(d, across));
            let sg = if l >= 0.0 { 1.0 } else { -1.0 };
            let al = l.abs();
            let at = |l: f64, w: f64| P2::new(fp.x + along.x * l + across.x * w, fp.y + along.y * l + across.y * w);
            let start = sg * js::min(exo, al);
            if w.abs() < 1e-9 * js::max(1.0, al) {
                out.push(Part::Line { a: at(start, 0.0), b: at(l, 0.0), role: "ext1" });
            } else {
                // a straight run from the feature, a slanted step across, a straight run to the end
                let a = js::min(2.0 * asz, al / 3.0);
                let b = js::min(w.abs(), al / 3.0);
                let k1 = l - sg * (a + b);
                let k2 = l - sg * a;
                if k1.abs() > start.abs() {
                    out.push(Part::Line { a: at(start, 0.0), b: at(k1, 0.0), role: "ext1" });
                }
                out.push(Part::Line { a: at(if k1.abs() > start.abs() { k1 } else { start }, 0.0), b: at(k2, w), role: "dim" });
                out.push(Part::Line { a: at(k2, w), b: at(l, w), role: "ext2" });
            }
            let dir_ang = along.y.jatan2(along.x) + if sg < 0.0 { std::f64::consts::PI } else { 0.0 };
            let ta = (h.readable)(dir_ang);
            let same = (ta - dir_ang).jcos() > 0.0;
            out.push(Part::Text { at: polar(loc, dir_ang, gap), ang: ta, ha: if same { "left" } else { "right" }, va: "middle" });
        }
        Some("arc") => {
            let (a0, a1, sweep) = (h.angular_sweep)(e);
            let c = pt(e, "c");
            let (rr, r) = (dist(c, pt(e, "loc")), dist(c, pt(e, "p1")));
            if rr < 1e-12 || r < 1e-12 {
                return out;
            }
            for (ang, role) in [(a0, "ext1"), (a1, "ext2")] {
                let fx = h.fxl;
                if rr > r + 1e-9 {
                    let from = match fx {
                        Some(fx) => rr - js::min(fx, rr - r),
                        None => r + exo,
                    };
                    out.push(Part::Line { a: polar(c, ang, from), b: polar(c, ang, rr + exe), role });
                } else if rr < r - 1e-9 && r - exo > rr - exe {
                    let from = match fx {
                        Some(fx) => rr + js::min(fx, r - rr),
                        None => r - exo,
                    };
                    out.push(Part::Line { a: polar(c, ang, from), b: polar(c, ang, js::max(0.0, rr - exe)), role });
                }
            }
            out.push(arc_part(c.x, c.y, rr, norm_angle(a0), norm_angle(a1), "role", json!("dim")));
            let (start, end) = (polar(c, a0, rr), polar(c, a1, rr));
            let half = std::f64::consts::FRAC_PI_2;
            if rr * sweep >= 2.0 * asz {
                out.push(Part::Arrow { at: start, ang: a0 - half, role: "arrow1" });
                out.push(Part::Arrow { at: end, ang: a1 + half, role: "arrow2" });
            } else {
                out.push(Part::Arrow { at: start, ang: a0 + half, role: "arrow1" });
                out.push(Part::Arrow { at: end, ang: a1 - half, role: "arrow2" });
            }
            let m = a0 + sweep / 2.0;
            let ta = (h.readable)(m - half);
            let outward = (ta + half - m).jcos() > 0.0;
            let t = polar(c, m, rr + gap);
            out.push(Part::Text { at: t, ang: ta, ha: "center", va: if outward { "bottom" } else { "top" } });
            // the arc symbol: a small cap before the value, standing on the text's base line
            let rs = txt * 0.45;
            let base = if outward { t } else { polar(t, ta + half, -txt) };
            let sc = polar(polar(base, ta + std::f64::consts::PI, tw / 2.0 + gap / 2.0 + rs), ta + half, txt * 0.15);
            out.push(arc_part(sc.x, sc.y, rs, norm_angle(ta), norm_angle(ta + std::f64::consts::PI), "sym", json!("arc")));
        }
        Some("jogged") => {
            let (c, p1, p2, loc) = (pt(e, "c"), pt(e, "p1"), pt(e, "p2"), pt(e, "loc"));
            let r = dist(c, p1);
            if r < 1e-12 {
                return out;
            }
            let ua = angle_of(p1, c);
            let u = P2::new(ua.jcos(), ua.jsin());
            let n = P2::new(-u.y, u.x);
            let rel = |p: P2| P2::new(p.x - p1.x, p.y - p1.y);
            let at = |l: f64, w: f64| P2::new(p1.x + u.x * l + n.x * w, p1.y + u.y * l + n.y * w);
            let (d, t_o) = (dot(rel(p2), n), dot(rel(p2), u));
            out.push(Part::Arrow { at: p1, ang: ua + std::f64::consts::PI, role: "arrow1" });

            let text_end = if d.abs() < 1e-9 * js::max(1.0, r) {
                out.push(Part::Line { a: p1, b: at(t_o, 0.0), role: "dim" });
                js::max(t_o, 2.0 * asz)
            } else {
                let sh = d.abs() / JOG_ANGLE.jtan();
                let lo = 2.0 * asz + sh / 2.0;
                let hi = js::max(lo, t_o - sh / 2.0);
                let t_j = js::min(js::max(dot(rel(loc), u), lo), hi);
                let a = at(t_j - sh / 2.0, 0.0);
                let b = at(t_j + sh / 2.0, d);
                out.push(Part::Line { a: p1, b: a, role: "dim" });
                out.push(Part::Line { a, b, role: "dim" });
                out.push(Part::Line { a: b, b: at(js::max(t_o, t_j + sh / 2.0), d), role: "dim" });
                t_j - sh / 2.0
            };
            let ta = (h.readable)(ua);
            out.push(Part::Text {
                at: polar(at(text_end / 2.0, 0.0), ta + std::f64::consts::FRAC_PI_2, gap),
                ang: ta,
                ha: "center",
                va: "bottom",
            });
        }
        _ => {}
    }
    out
}

fn is_cut_role(r: Option<&str>) -> bool {
    matches!(r, Some("ext1" | "ext2" | "dim" | "dim1" | "dim2"))
}

/// `cuttable(parts)`: the indexes in `parts` of the lines and arcs DIMBREAK can cut, in build order (the index a cut names is
/// the position in this list).
pub fn cuttable(parts: &[Value]) -> Vec<usize> {
    parts
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            matches!(p.get("type").and_then(Value::as_str), Some("line" | "arc")) && is_cut_role(p.get("role").and_then(Value::as_str))
        })
        .map(|(i, _)| i)
        .collect()
}

fn set(p: &Value, k: &str, x: f64) -> Value {
    let mut p = p.clone();
    if let Some(o) = p.as_object_mut() {
        o.insert(k.into(), js_num(x));
    }
    p
}
fn piece(p: &Value, f0: f64, f1: f64) -> Value {
    let (x1, y1, x2, y2) = (f(p.get("x1")), f(p.get("y1")), f(p.get("x2")), f(p.get("y2")));
    let lerp = |t: f64| (x1 + (x2 - x1) * t, y1 + (y2 - y1) * t);
    let (a, b) = (lerp(f0), lerp(f1));
    let mut q = set(p, "x1", a.0);
    for (k, v) in [("y1", a.1), ("x2", b.0), ("y2", b.1)] {
        q = set(&q, k, v);
    }
    q
}
fn arc_sweep(p: &Value) -> f64 {
    let sw = norm_angle(f(p.get("a1")) - f(p.get("a0")));
    if sw < 1e-12 { TAU } else { sw }
}

/// Clean cuts → merged [f0, f1] ranges per part index.
fn cuts_by_part(brk: Option<&Value>) -> HashMap<usize, Vec<[f64; 2]>> {
    let mut by: HashMap<usize, Vec<[f64; 2]>> = HashMap::new();
    let get = |k: &str| brk.and_then(|b| b.get(k)).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    for c in get("au").iter().chain(get("man").iter()) {
        let Some(c) = c.as_array() else { continue };
        let i = c.first().and_then(Value::as_f64).filter(|i| i.fract() == 0.0 && *i >= 0.0);
        let (a, b) =
            (c.get(1).and_then(Value::as_f64).filter(|x| x.is_finite()), c.get(2).and_then(Value::as_f64).filter(|x| x.is_finite()));
        let (Some(i), Some(a), Some(b)) = (i, a, b) else { continue };
        let f0 = js::max(0.0, js::min(a, b));
        let f1 = js::min(1.0, js::max(a, b));
        if f1 - f0 < 1e-9 {
            continue;
        }
        by.entry(i as usize).or_default().push([f0, f1]);
    }
    for list in by.values_mut() {
        list.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut m: Vec<[f64; 2]> = Vec::new();
        for r in list.iter() {
            match m.last_mut() {
                Some(last) if r[0] <= last[1] + 1e-9 => last[1] = js::max(last[1], r[1]),
                _ => m.push(*r),
            }
        }
        *list = m;
    }
    by
}

/// `applyExtras(e, out, h)`: per-dimension extras, on the raw part list before the style is applied (so the roles are still
/// there): breaks, a linear jog, an inspection frame. Changes `out` in place. `txt` is the text height (`h.txt`).
pub fn apply_extras(e: &Value, out: &mut Vec<Value>, txt: f64) {
    // --- breaks (DIMBREAK)
    if let Some(brk) = e.get("brk").filter(|b| js::truthy(Some(b))) {
        let by = cuts_by_part(Some(brk));
        let targets = cuttable(out);
        // each part is found again by identity in the JavaScript; going from the last keeps the positions valid
        for (i, &at) in targets.iter().enumerate().rev() {
            let Some(cuts) = by.get(&i) else { continue };
            let mut keep: Vec<[f64; 2]> = Vec::new();
            let mut from = 0.0;
            for [f0, f1] in cuts {
                if f0 - from > 1e-9 {
                    keep.push([from, *f0]);
                }
                from = *f1;
            }
            if 1.0 - from > 1e-9 {
                keep.push([from, 1.0]);
            }
            let p = out[at].clone();
            let is_line = p.get("type").and_then(Value::as_str) == Some("line");
            let repl: Vec<Value> = keep
                .iter()
                .map(|[f0, f1]| {
                    if is_line {
                        piece(&p, *f0, *f1)
                    } else {
                        let a0 = f(p.get("a0"));
                        let sw = arc_sweep(&p);
                        set(&set(&p, "a0", norm_angle(a0 + sw * f0)), "a1", norm_angle(a0 + sw * f1))
                    }
                })
                .collect();
            out.splice(at..=at, repl);
        }
    }
    // --- a jog on a linear dimension's line (DIMJOGLINE)
    let kind = e.get("kind").and_then(Value::as_str);
    if matches!(kind, Some("linear" | "aligned")) && e.get("jogf").and_then(Value::as_f64).is_some_and(f64::is_finite) {
        let is_dim = |p: &Value| {
            p.get("type").and_then(Value::as_str) == Some("line")
                && matches!(p.get("role").and_then(Value::as_str), Some("dim" | "dim1" | "dim2"))
        };
        let lines: Vec<usize> = out.iter().enumerate().filter(|(_, p)| is_dim(p)).map(|(i, _)| i).collect();
        if let Some(&fi) = lines.first() {
            // the whole dimension line, end to end
            let first = out[fi].clone();
            let (fx1, fy1) = (f(first.get("x1")), f(first.get("y1")));
            let ang = (f(first.get("y2")) - fy1).jatan2(f(first.get("x2")) - fx1);
            let u = P2::new(ang.jcos(), ang.jsin());
            let n = P2::new(-u.y, u.x);
            let t_of = |x: f64, y: f64| (x - fx1) * u.x + (y - fy1) * u.y;
            let ends = |p: &Value| (t_of(f(p.get("x1")), f(p.get("y1"))), t_of(f(p.get("x2")), f(p.get("y2"))));
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for &i in &lines {
                let (a, b) = ends(&out[i]);
                for v in [a, b] {
                    lo = js::min(lo, v);
                    hi = js::max(hi, v);
                }
            }
            let jogh = f(e.get("jogh"));
            let hh = (if jogh > 0.0 { jogh } else { JOG_HEIGHT_FACTOR * txt }) / 2.0;
            let a = hh * 0.6;
            let jogf = e.get("jogf").and_then(Value::as_f64).unwrap_or(0.0);
            let tj = lo + (hi - lo) * js::max(0.0, js::min(1.0, jogf));
            let at = |l: f64, w: f64| P2::new(fx1 + u.x * l + n.x * w, fy1 + u.y * l + n.y * w);
            let host = lines.iter().copied().find(|&i| {
                let (a0, b0) = ends(&out[i]);
                let (t0, t1) = (js::min(a0, b0), js::max(a0, b0));
                tj - a >= t0 - 1e-9 && tj + a <= t1 + 1e-9
            });
            if let Some(hi_) = host {
                let host = out[hi_].clone();
                let (h0, h1) = ends(&host);
                let fwd = h1 >= h0;
                let (pa, pb, pc, pd) = (at(tj - a, 0.0), at(tj - a / 2.0, hh), at(tj + a / 2.0, -hh), at(tj + a, 0.0));
                let seg = |p: P2, q: P2| {
                    let mut s = set(&host, "x1", p.x);
                    for (k, v) in [("y1", p.y), ("x2", q.x), ("y2", q.y)] {
                        s = set(&s, k, v);
                    }
                    s
                };
                let s0 = P2::new(f(host.get("x1")), f(host.get("y1")));
                let s1 = P2::new(f(host.get("x2")), f(host.get("y2")));
                let repl = if fwd {
                    vec![seg(s0, pa), seg(pa, pb), seg(pb, pc), seg(pc, pd), seg(pd, s1)]
                } else {
                    vec![seg(s0, pd), seg(pd, pc), seg(pc, pb), seg(pb, pa), seg(pa, s1)]
                };
                let repl: Vec<Value> = repl
                    .into_iter()
                    .filter(|p| js::hypot(f(p.get("x2")) - f(p.get("x1")), f(p.get("y2")) - f(p.get("y1"))) > 1e-12)
                    .collect();
                out.splice(hi_..=hi_, repl);
            }
        }
    }
    // --- an inspection frame (DIMINSPECT): [ label | value | rate ] in a round or pointed frame
    let Some(insp) = e.get("insp").filter(|i| i.is_object() || i.is_array()) else { return };
    let Some(ti) = out.iter().position(|p| p.get("role").and_then(Value::as_str) == Some("text")) else { return };
    let tx = out[ti].clone();
    let hgt = f(tx.get("h"));
    let pad = hgt * 0.4;
    let hh = hgt + 2.0 * pad;
    let w_of = |s: &str| advance(s) / 1000.0 * hgt * FONT_EM;
    struct Field {
        s: String,
        main: bool,
        w: f64,
    }
    let word = |k: &str| match insp.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::trim(&js::to_js_string(v)).to_string(),
    };
    let (label, rate) = (word("label"), word("rate"));
    let tx_s = tx.get("s").map_or_else(|| "undefined".to_string(), js::to_js_string);
    let mut fields: Vec<Field> = Vec::new();
    if !label.is_empty() {
        fields.push(Field { s: label, main: false, w: 0.0 });
    }
    fields.push(Field { s: tx_s.clone(), main: true, w: 0.0 });
    if !rate.is_empty() {
        fields.push(Field { s: rate, main: false, w: 0.0 });
    }
    for fl in &mut fields {
        fl.w = w_of(&fl.s) + 2.0 * pad;
    }
    let total: f64 = fields.iter().fold(0.0, |a, fl| a + fl.w);
    let rot = if js::truthy(tx.get("rot")) { f(tx.get("rot")) } else { 0.0 };
    let ux = P2::new(rot.jcos(), rot.jsin());
    let uy = P2::new(-ux.y, ux.x);
    // the middle of the value as dims.js placed it
    let tw0 = w_of(&tx_s);
    let ha = tx.get("ha").and_then(Value::as_str);
    let va = tx.get("va").and_then(Value::as_str);
    let dx = match ha {
        Some("left") => tw0 / 2.0,
        Some("right") => -tw0 / 2.0,
        _ => 0.0,
    };
    let dy = match va {
        Some("bottom") => hgt / 2.0 + pad,
        Some("top") => -hgt / 2.0 - pad,
        _ => 0.0,
    };
    let (tx_x, tx_y) = (f(tx.get("x")), f(tx.get("y")));
    let c = P2::new(tx_x + ux.x * dx + uy.x * dy, tx_y + ux.y * dx + uy.y * dy);
    let at = |l: f64, w: f64| P2::new(c.x + ux.x * l + uy.x * w, c.y + ux.y * l + uy.y * w);
    let line = |p: P2, q: P2| json!({"type": "line", "layer": "0", "color": 0, "x1": js_num(p.x), "y1": js_num(p.y), "x2": js_num(q.x), "y2": js_num(q.y), "insp": true});
    let shape = insp.get("shape").and_then(Value::as_str);
    let mut x = -total / 2.0;
    let mut extra: Vec<Value> = Vec::new();
    let mut main_at: Option<P2> = None;
    for (i, fl) in fields.iter().enumerate() {
        let mid = at(x + fl.w / 2.0, 0.0);
        if fl.main {
            main_at = Some(mid);
        } else {
            extra.push(json!({"type": "text", "layer": "0", "color": 0, "x": js_num(mid.x), "y": js_num(mid.y), "h": js_num(hgt), "rot": js_num(norm_angle(rot)), "s": fl.s, "ha": "center", "va": "middle", "wf": 1, "insp": true}));
        }
        if i > 0 && shape != Some("none") {
            extra.push(line(at(x, -hh / 2.0), at(x, hh / 2.0)));
        }
        x += fl.w;
    }
    if shape != Some("none") {
        extra.push(line(at(-total / 2.0, hh / 2.0), at(total / 2.0, hh / 2.0)));
        extra.push(line(at(-total / 2.0, -hh / 2.0), at(total / 2.0, -hh / 2.0)));
        if shape == Some("angular") {
            let tip_l = at(-total / 2.0 - hh / 2.0, 0.0);
            let tip_r = at(total / 2.0 + hh / 2.0, 0.0);
            extra.push(line(at(-total / 2.0, hh / 2.0), tip_l));
            extra.push(line(tip_l, at(-total / 2.0, -hh / 2.0)));
            extra.push(line(at(total / 2.0, hh / 2.0), tip_r));
            extra.push(line(tip_r, at(total / 2.0, -hh / 2.0)));
        } else {
            let (cl, cr) = (at(-total / 2.0, 0.0), at(total / 2.0, 0.0));
            let half = std::f64::consts::FRAC_PI_2;
            for (ctr, a0, a1) in [(cl, rot + half, rot - half), (cr, rot - half, rot + half)] {
                let mut m = Map::new();
                m.insert("type".into(), json!("arc"));
                m.insert("layer".into(), json!("0"));
                m.insert("color".into(), json!(0));
                for (k, v) in [("cx", ctr.x), ("cy", ctr.y), ("r", hh / 2.0), ("a0", norm_angle(a0)), ("a1", norm_angle(a1))] {
                    m.insert(k.into(), js_num(v));
                }
                m.insert("insp".into(), json!(true));
                extra.push(Value::Object(m));
            }
        }
    }
    if let (Some(mid), Some(o)) = (main_at, out[ti].as_object_mut()) {
        o.insert("x".into(), js_num(mid.x));
        o.insert("y".into(), js_num(mid.y));
        o.insert("ha".into(), json!("center"));
        o.insert("va".into(), json!("middle"));
    }
    out.extend(extra);
}
