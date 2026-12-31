//! curtain/layout.js (BimCraft 0.17.0): a curtain system worked out from its outline and its grid. Host-free, no DOM, no IFC. One unit of
//! length throughout (the apps: millimetres), in the coordinates of the system's own plane: u along it, v up it.
//!
//! A system is `{ outline: [[u, v] …], linesU: [{ at, m }], linesV: [{ at, m }], border, mullion: { width, depth }, panel: { thickness },
//! ends: [start | null, end | null] }` as the JavaScript reads it (see the header of curtain/layout.js for the rules of the mullions, the
//! border, the corner posts and the mitred ends). `layout_curtain` gives back what the JavaScript gives: `{ panels, mullions, outline,
//! linesU, linesV, totals }` as JSON. The grid-line list helpers (`clean_lines`, `lines_at_spacing`, `add_line`, `remove_line`,
//! `move_line`, `set_mullions`, `nearest_line`, `lines_text`, `parse_lines`) are here too.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Map, Value as J};

use crate::js::{self, num_str};
use crate::jsv::{self, jnum, jobj, jstr};
use crate::workplane_plane::{clip_convex, clip_segment, inset_convex, is_convex, poly_area};

type V2 = [f64; 2];

/// Two grid lines closer than this are one.
pub const TOL: f64 = 1.0;

/// A grid line: where it is, and whether it carries a mullion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    pub m: bool,
}

impl Line {
    pub fn to_json(&self) -> J {
        jobj(vec![("at", jnum(self.at)), ("m", J::Bool(self.m))])
    }
}

/// A stable sort by `at` (the JavaScript's `(a, b) => a.at - b.at`; a NaN never breaks it).
fn sort_lines(v: &mut [Line]) {
    for i in 1..v.len() {
        let mut k = i;
        while k > 0 && v[k - 1].at - v[k].at > 0.0 {
            v.swap(k - 1, k);
            k -= 1;
        }
    }
}

/// `cleanLines(list, lo, hi, tol)`: the lines inside (lo, hi), sorted, none within tol of another or of an end.
pub fn clean_lines(list: Option<&J>, lo: f64, hi: f64, tol: f64) -> Vec<Line> {
    let mut items: Vec<Line> = Vec::new();
    if let Some(J::Array(a)) = list {
        for x in a {
            if !jsv::truthy(Some(x)) {
                continue;
            }
            let at = jsv::num(jsv::get(x, "at"));
            if !at.is_finite() {
                continue;
            }
            let m = match jsv::get(x, "m") {
                Some(J::Bool(false)) => false,
                Some(J::Number(n)) => n.as_f64() != Some(0.0),
                _ => true,
            };
            items.push(Line { at, m });
        }
    }
    sort_lines(&mut items);
    let mut out: Vec<Line> = Vec::new();
    for l in items {
        if l.at <= lo + tol || l.at >= hi - tol {
            continue;
        }
        if let Some(last) = out.last() {
            if l.at - last.at < tol {
                continue;
            }
        }
        out.push(l);
    }
    out
}

/// `linesAtSpacing(lo, hi, spacing, m)`: lines every `spacing` from lo (none at the ends).
pub fn lines_at_spacing(lo: f64, hi: f64, spacing: f64, m: bool) -> Vec<Line> {
    let mut out = Vec::new();
    if !(spacing > TOL) {
        return out;
    }
    for k in 1..100_000 {
        let at = lo + f64::from(k) * spacing;
        if at >= hi - TOL {
            break;
        }
        out.push(Line { at, m });
    }
    out
}

/// `addLine(lines, at, m)`: a new list with a line at `at` (any line within TOL of it replaced).
pub fn add_line(lines: &[Line], at: f64, m: bool) -> Vec<Line> {
    let mut v: Vec<Line> = lines.iter().filter(|l| (l.at - at).abs() >= TOL).copied().collect();
    v.push(Line { at, m });
    sort_lines(&mut v);
    v
}

/// `removeLine(lines, i)`.
pub fn remove_line(lines: &[Line], i: usize) -> Vec<Line> {
    lines.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, l)| *l).collect()
}

/// `moveLine(lines, i, at)`: line `i` moved to `at` (the list as it was when there is no line `i`).
pub fn move_line(lines: &[Line], i: usize, at: f64) -> Vec<Line> {
    match lines.get(i) {
        Some(l) => add_line(&remove_line(lines, i), at, l.m),
        None => lines.to_vec(),
    }
}

/// `setMullions(lines, on, i)`: every line (or line `i`) carries a mullion or not.
pub fn set_mullions(lines: &[Line], on: bool, i: Option<usize>) -> Vec<Line> {
    lines.iter().enumerate().map(|(k, l)| if i.is_none() || i == Some(k) { Line { at: l.at, m: on } } else { *l }).collect()
}

/// `nearestLine(lines, at)`: the index of the line nearest `at`, or -1.
pub fn nearest_line(lines: &[Line], at: f64) -> i64 {
    let mut best = -1i64;
    let mut bd = f64::INFINITY;
    for (i, l) in lines.iter().enumerate() {
        let d = (l.at - at).abs();
        if d < bd {
            bd = d;
            best = i as i64;
        }
    }
    best
}

fn r3(v: f64) -> f64 {
    js::round(v * 1000.0) / 1000.0
}

/// `linesText(lines)`: "1500:1;3000:0" (at:mullion).
pub fn lines_text(lines: &[Line]) -> String {
    lines.iter().map(|l| format!("{}:{}", num_str(r3(l.at)), if l.m { 1 } else { 0 })).collect::<Vec<_>>().join(";")
}

/// `parseLines(text)`: the lines of a text "1500:1;3000:0" (a missing mullion flag is a mullion).
pub fn parse_lines(text: &str) -> Vec<Line> {
    text.split(';')
        .map(js::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let mut it = s.split(':');
            let a = it.next().unwrap_or("");
            let m = it.next();
            Line { at: js::str_num(a), m: m.is_none_or(|x| x != "0") }
        })
        .filter(|l| l.at.is_finite())
        .collect()
}

fn perimeter(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += js::hypot3(b[0] - a[0], b[1] - a[1], 0.0);
    }
    s
}

fn pts_json(p: &[V2]) -> J {
    J::Array(p.iter().map(|q| J::Array(vec![jnum(q[0]), jnum(q[1])])).collect())
}

/// A mitred end's cut: `{ c, k }`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    c: f64,
    k: f64,
    upto: f64,
}

fn cut_json(c: Option<Cut>) -> J {
    match c {
        Some(c) => jobj(vec![("c", jnum(c.c)), ("k", jnum(c.k))]),
        None => J::Null,
    }
}
fn mit_json(a: Option<Cut>, b: Option<Cut>) -> J {
    J::Array(vec![cut_json(a), cut_json(b)])
}

fn fold_min(v: &[f64]) -> f64 {
    v.iter().copied().fold(f64::INFINITY, js::min)
}
fn fold_max(v: &[f64]) -> f64 {
    v.iter().copied().fold(f64::NEG_INFINITY, js::max)
}

fn is_finite_num(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}

/// `layoutCurtain(sys)`: the panes and mullions of a curtain system, and their totals.
pub fn layout_curtain(sys: &J) -> J {
    let raw: Vec<V2> = match jsv::get(sys, "outline") {
        Some(J::Array(a)) => a.iter().map(|p| [jsv::num(arr_at(p, 0)), jsv::num(arr_at(p, 1))]).collect(),
        _ => Vec::new(),
    };
    let mut outline = raw;
    if outline.len() < 3 || poly_area(&outline).abs() < 1e-6 {
        let totals = jobj(vec![
            ("area", jnum(0.0)),
            ("panels", jnum(0.0)),
            ("gross", jnum(0.0)),
            ("net", jnum(0.0)),
            ("mullions", jnum(0.0)),
            ("mullionLength", jnum(0.0)),
        ]);
        return jobj(vec![("panels", J::Array(vec![])), ("mullions", J::Array(vec![])), ("totals", totals), ("error", jstr("outline"))]);
    }
    if poly_area(&outline) < 0.0 {
        outline.reverse();
    }
    let us: Vec<f64> = outline.iter().map(|p| p[0]).collect();
    let vs: Vec<f64> = outline.iter().map(|p| p[1]).collect();
    let (u_min, u_max, v_min, v_max) = (fold_min(&us), fold_max(&us), fold_min(&vs), fold_max(&vs));
    let lu = clean_lines(jsv::get(sys, "linesU"), u_min, u_max, TOL);
    let lv = clean_lines(jsv::get(sys, "linesV"), v_min, v_max, TOL);
    let width = jsv::num(jsv::get_o(jsv::get(sys, "mullion"), "width"));
    let mw = js::max(0.0, if width.is_nan() || width == 0.0 { 0.0 } else { width });
    let border = jsv::truthy(jsv::get(sys, "border")) && mw > 0.0;
    let convex = is_convex(&outline);
    // a corner post at an end: the setback there instead of the border mullion
    let square = outline.len() == 4 && outline.iter().all(|p| (p[0] == u_min || p[0] == u_max) && (p[1] == v_min || p[1] == v_max));
    let ends = jsv::get(sys, "ends");
    let end_at = |i: usize| -> Option<&J> {
        match ends {
            Some(J::Array(a)) => a.get(i),
            _ => None,
        }
    };
    let num_end = |x: Option<&J>| -> Option<f64> {
        match x {
            Some(J::Number(n)) if square => n.as_f64().filter(|v| *v >= 0.0 && v.is_finite()),
            _ => None,
        }
    };
    let mitre = |x: Option<&J>| -> Option<Cut> {
        if !square {
            return None;
        }
        let x = x?;
        if !matches!(x, J::Object(_)) {
            return None;
        }
        let c = is_finite_num(jsv::get(x, "c"))?;
        let k = is_finite_num(jsv::get(x, "k"))?;
        let upto = jsv::num(jsv::get(x, "upto"));
        Some(Cut { c, k, upto })
    };
    let (ma, mb) = (mitre(end_at(0)), mitre(end_at(1)));
    let top = |m: Option<Cut>| -> f64 {
        match m {
            Some(m) if m.upto > 0.0 && v_min + m.upto < v_max - 1.0 => v_min + m.upto,
            _ => v_max,
        }
    };
    let (ta, tb) = (top(ma), top(mb));
    let ea: Option<f64> = match ma {
        Some(m) => Some(m.c),
        None => num_end(end_at(0)),
    };
    let eb: Option<f64> = match mb {
        Some(m) => Some(m.c),
        None => num_end(end_at(1)),
    };
    let posted = ea.is_some() || eb.is_some();
    let cut_of = |m: Option<Cut>| m.map(|c| Cut { c: c.c, k: c.k, upto: 0.0 });
    let bw0 = if border { mw } else { 0.0 };
    let low_u = u_min + ea.unwrap_or(bw0);
    let high_u = u_max - eb.unwrap_or(bw0);
    let inner: Option<Vec<V2>> = if posted {
        if high_u - low_u > 1e-6 && v_max - v_min > 2.0 * bw0 {
            Some(vec![[low_u, v_min + bw0], [high_u, v_min + bw0], [high_u, v_max - bw0], [low_u, v_max - bw0]])
        } else {
            None
        }
    } else if border {
        if convex { inset_convex(&outline, mw) } else { Some(outline.clone()) }
    } else {
        Some(outline.clone())
    };
    let mut u: Vec<f64> = vec![u_min];
    u.extend(lu.iter().map(|l| l.at));
    u.push(u_max);
    let mut v: Vec<f64> = vec![v_min];
    v.extend(lv.iter().map(|l| l.at));
    v.push(v_max);
    let mut m_u: Vec<bool> = vec![false];
    m_u.extend(lu.iter().map(|l| l.m && mw > 0.0));
    m_u.push(false);
    let mut m_v: Vec<bool> = vec![false];
    m_v.extend(lv.iter().map(|l| l.m && mw > 0.0));
    m_v.push(false);
    let mut panels: Vec<J> = Vec::new();
    let (mut gross_sum, mut net_sum) = (0.0f64, 0.0f64);
    let rect_of = |x0: f64, y0: f64, x1: f64, y1: f64| -> Vec<V2> { vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]] };
    for i in 0..u.len().saturating_sub(1) {
        for j in 0..v.len().saturating_sub(1) {
            let rect = rect_of(u[i], v[j], u[i + 1], v[j + 1]);
            let cell = clip_convex(&outline, &rect);
            if cell.len() < 3 {
                continue;
            }
            let gross = poly_area(&cell).abs();
            if gross < 1.0 {
                continue;
            }
            let g0 = u[i] + if m_u[i] { mw / 2.0 } else { 0.0 };
            let g1 = u[i + 1] - if m_u[i + 1] { mw / 2.0 } else { 0.0 };
            let h0 = v[j] + if m_v[j] { mw / 2.0 } else { 0.0 };
            let h1 = v[j + 1] - if m_v[j + 1] { mw / 2.0 } else { 0.0 };
            let first = i == 0 && ma.is_some();
            let last = i + 2 == u.len() && mb.is_some();
            if first || last {
                // the pane at a mitred end; split where the lower neighbor's mitre stops
                if inner.is_none() {
                    continue;
                }
                let y0 = js::max(h0, v_min + bw0);
                let y1 = js::min(h1, v_max - bw0);
                let mut marks: Vec<f64> = vec![y0];
                for t in [if first { ta } else { v_max }, if last { tb } else { v_max }] {
                    if t < v_max && t > y0 + 1.0 && t < y1 - 1.0 {
                        marks.push(t);
                    }
                }
                marks.push(y1);
                for a in 1..marks.len() {
                    let mut k = a;
                    while k > 0 && marks[k - 1] - marks[k] > 0.0 {
                        marks.swap(k - 1, k);
                        k -= 1;
                    }
                }
                for n in 0..marks.len().saturating_sub(1) {
                    let (a, b) = (marks[n], marks[n + 1]);
                    if !(b - a > 1e-6) {
                        continue;
                    }
                    let cut_a = if first && a < ta - 1.0 { cut_of(ma) } else { None };
                    let cut_b = if last && a < tb - 1.0 { cut_of(mb) } else { None };
                    let x0 = if first {
                        match cut_a {
                            Some(c) => u_min + c.c,
                            None => u_min + bw0,
                        }
                    } else {
                        js::max(g0, low_u)
                    };
                    let x1 = if last {
                        match cut_b {
                            Some(c) => u_max - c.c,
                            None => u_max - bw0,
                        }
                    } else {
                        js::min(g1, high_u)
                    };
                    if !(x1 - x0 > 1e-6) {
                        continue;
                    }
                    let glass = rect_of(x0, a, x1, b);
                    let net = (x1 - x0) * (b - a);
                    if net < 1.0 {
                        continue;
                    }
                    let g = if n > 0 { 0.0 } else { gross };
                    let mut m = Map::new();
                    m.insert("i".into(), jnum(i as f64));
                    m.insert("j".into(), jnum(j as f64));
                    m.insert("cell".into(), pts_json(&cell));
                    m.insert("glass".into(), pts_json(&glass));
                    m.insert("gross".into(), jnum(g));
                    m.insert("net".into(), jnum(net));
                    m.insert("perimeter".into(), jnum(perimeter(&glass)));
                    if cut_a.is_some() || cut_b.is_some() {
                        m.insert("mit".into(), mit_json(cut_a, cut_b));
                    }
                    gross_sum += g;
                    net_sum += net;
                    panels.push(J::Object(m));
                }
                continue;
            }
            let mut glass: Vec<V2> = Vec::new();
            if g1 - g0 > 1e-6 && h1 - h0 > 1e-6 {
                if let Some(inn) = &inner {
                    glass = clip_convex(inn, &rect_of(g0, h0, g1, h1));
                }
            }
            let net = if glass.len() >= 3 { poly_area(&glass).abs() } else { 0.0 };
            if net < 1.0 {
                continue;
            }
            panels.push(jobj(vec![
                ("i", jnum(i as f64)),
                ("j", jnum(j as f64)),
                ("cell", pts_json(&cell)),
                ("glass", pts_json(&glass)),
                ("gross", jnum(gross)),
                ("net", jnum(net)),
                ("perimeter", jnum(perimeter(&glass))),
            ]));
            gross_sum += gross;
            net_sum += net;
        }
    }
    let mut mullions: Vec<J> = Vec::new();
    let mut mull_len = 0.0f64;
    if mw > 0.0 {
        let bw = if border { mw } else { 0.0 };
        for (k, l) in lu.iter().enumerate() {
            if !l.m || (posted && ((ea.is_some() && l.at - mw / 2.0 < low_u) || (eb.is_some() && l.at + mw / 2.0 > high_u))) {
                continue;
            }
            for [a, b] in clip_segment(&outline, [l.at, v_min - 1.0], [l.at, v_max + 1.0]) {
                let a2 = [a[0], a[1] + bw];
                let b2 = [b[0], b[1] - bw];
                if b2[1] - a2[1] > 1e-6 {
                    let len = b2[1] - a2[1];
                    mullions.push(jobj(vec![
                        ("kind", jstr("u")),
                        ("line", jnum(k as f64)),
                        ("a", pts_json(&[a2])[0].clone()),
                        ("b", pts_json(&[b2])[0].clone()),
                        ("length", jnum(len)),
                    ]));
                    mull_len += len;
                }
            }
        }
        for (k, l) in lv.iter().enumerate() {
            if !l.m {
                continue;
            }
            for [a, b] in clip_segment(&outline, [u_min - 1.0, l.at], [u_max + 1.0, l.at]) {
                // stops against every u-line mullion that crosses it and against the border
                let cut_a = if ma.is_some() && l.at < ta - 1.0 { cut_of(ma) } else { None };
                let cut_b = if mb.is_some() && l.at < tb - 1.0 { cut_of(mb) } else { None };
                let from =
                    if posted && ea.is_some() { if ma.is_some() && cut_a.is_none() { u_min + bw } else { low_u } } else { a[0] + bw };
                let to = if posted && eb.is_some() { if mb.is_some() && cut_b.is_none() { u_max - bw } else { high_u } } else { b[0] - bw };
                let mut cuts: Vec<f64> = vec![from];
                for q in &lu {
                    if q.m
                        && (!posted || (q.at - mw / 2.0 > from - 1e-6 && q.at + mw / 2.0 < to + 1e-6))
                        && q.at > a[0] + 1e-6
                        && q.at < b[0] - 1e-6
                    {
                        cuts.push(q.at - mw / 2.0);
                        cuts.push(q.at + mw / 2.0);
                    }
                }
                cuts.push(to);
                let mut c = 0;
                while c + 1 < cuts.len() {
                    if cuts[c + 1] - cuts[c] > 1e-6 {
                        let at0 = if c == 0 { cut_a } else { None };
                        let at1 = if c + 2 >= cuts.len() { cut_b } else { None };
                        let len = cuts[c + 1] - cuts[c];
                        let mut m = Map::new();
                        m.insert("kind".into(), jstr("v"));
                        m.insert("line".into(), jnum(k as f64));
                        m.insert("a".into(), pts_json(&[[cuts[c], l.at]])[0].clone());
                        m.insert("b".into(), pts_json(&[[cuts[c + 1], l.at]])[0].clone());
                        m.insert("length".into(), jnum(len));
                        if at0.is_some() || at1.is_some() {
                            m.insert("mit".into(), mit_json(at0, at1));
                        }
                        mullions.push(J::Object(m));
                        mull_len += len;
                    }
                    c += 2;
                }
            }
        }
        if border {
            let n = outline.len();
            let steep = |i: usize| {
                let (a, b) = (outline[i], outline[(i + 1) % n]);
                (b[1] - a[1]).abs() >= (b[0] - a[0]).abs()
            };
            for i in 0..n {
                let (a, b) = (outline[i], outline[(i + 1) % n]);
                let l = js::hypot3(b[0] - a[0], b[1] - a[1], 0.0);
                if l < 1e-6 {
                    continue;
                }
                let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                let inw = [-d[1], d[0]];
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let cut = |o: usize| -> f64 {
                    if steep(i) && !steep(o) {
                        0.0
                    } else if steep(i) == steep(o) {
                        if i < o { 0.0 } else { mw }
                    } else {
                        mw
                    }
                };
                let mut cut_a = cut(prev);
                let mut cut_b = cut(next);
                let mut mit: Option<(Option<Cut>, Option<Cut>)> = None;
                let mut from: Option<f64> = None;
                if posted {
                    if steep(i) {
                        let at_start = (a[0] - u_min).abs() < 1e-6;
                        let (m, t) = if at_start { (ma, ta) } else { (mb, tb) };
                        if m.is_some() && t < v_max {
                            from = Some(t);
                        } else if (if at_start { ea } else { eb }).is_some() {
                            continue;
                        }
                    } else {
                        let low = if (a[1] + b[1]) / 2.0 < (v_min + v_max) / 2.0 { v_min } else { v_max - mw };
                        let at = |m: Option<Cut>, t: f64, e: Option<f64>| -> (Option<f64>, Option<Cut>) {
                            if m.is_some() && !(low < t - 1.0) { (Some(mw), None) } else { (e, cut_of(m)) }
                        };
                        let s0 = at(ma, ta, ea);
                        let s1 = at(mb, tb, eb);
                        let (first_e, second_e) = if d[0] > 0.0 { (s0, s1) } else { (s1, s0) };
                        if let Some(x) = first_e.0 {
                            cut_a = x;
                        }
                        if let Some(x) = second_e.0 {
                            cut_b = x;
                        }
                        if s0.1.is_some() || s1.1.is_some() {
                            mit = Some((s0.1, s1.1));
                        }
                    }
                }
                let len = l - cut_a - cut_b;
                if len <= 1e-6 {
                    continue;
                }
                let p = [a[0] + d[0] * cut_a + inw[0] * mw / 2.0, a[1] + d[1] * cut_a + inw[1] * mw / 2.0];
                let q = [b[0] - d[0] * cut_b + inw[0] * mw / 2.0, b[1] - d[1] * cut_b + inw[1] * mw / 2.0];
                if let Some(fr) = from {
                    // from the lower neighbor's height to the head
                    let hi = js::max(p[1], q[1]);
                    let lo = js::max(fr, js::min(p[1], q[1]));
                    if hi - lo > 1e-6 {
                        mullions.push(jobj(vec![
                            ("kind", jstr("border")),
                            ("line", jnum(i as f64)),
                            ("a", pts_json(&[[p[0], lo]])[0].clone()),
                            ("b", pts_json(&[[p[0], hi]])[0].clone()),
                            ("length", jnum(hi - lo)),
                        ]));
                        mull_len += hi - lo;
                    }
                    continue;
                }
                let mut m = Map::new();
                m.insert("kind".into(), jstr("border"));
                m.insert("line".into(), jnum(i as f64));
                m.insert("a".into(), pts_json(&[p])[0].clone());
                m.insert("b".into(), pts_json(&[q])[0].clone());
                m.insert("length".into(), jnum(len));
                if let Some((x, y)) = mit {
                    m.insert("mit".into(), mit_json(x, y));
                }
                mullions.push(J::Object(m));
                mull_len += len;
            }
        }
    }
    let totals = jobj(vec![
        ("area", jnum(poly_area(&outline).abs())),
        ("panels", jnum(panels.len() as f64)),
        ("gross", jnum(gross_sum)),
        ("net", jnum(net_sum)),
        ("mullions", jnum(mullions.len() as f64)),
        ("mullionLength", jnum(mull_len)),
        ("uMin", jnum(u_min)),
        ("uMax", jnum(u_max)),
        ("vMin", jnum(v_min)),
        ("vMax", jnum(v_max)),
    ]);
    jobj(vec![
        ("panels", J::Array(panels)),
        ("mullions", J::Array(mullions)),
        ("outline", pts_json(&outline)),
        ("linesU", J::Array(lu.iter().map(Line::to_json).collect())),
        ("linesV", J::Array(lv.iter().map(Line::to_json).collect())),
        ("totals", totals),
    ])
}

/// `p[i]` of an array.
fn arr_at(p: &J, i: usize) -> Option<&J> {
    match p {
        J::Array(a) => a.get(i),
        _ => None,
    }
}
