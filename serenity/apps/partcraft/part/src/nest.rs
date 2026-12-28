//! nest.js — one nesting engine for sheet goods (0.6 LC.17; DOM-free, import-free).
//! Ported so far: the geometry helpers `flatten(loop, sag)`, `loopArea(loop)` and `regionArea(loops)` that the offcut
//! stock reader needs, and the DXF reader `readOutlines` with `chain`, `partsFromLoops` and `inRegion`. The nesting, DXF
//! writing and checking parts of nest.js are still open.

use crate::js;
use crate::jv;
use serde_json::Value;

fn g(p: &Value, k: &str) -> f64 {
    jv::as_num(p.get(k)).unwrap_or(f64::NAN)
}

/// `flatten(loop, sag = 0.05)`: a loop with bulges → points along it (arcs as chords whose sag is at most `sag`).
pub fn flatten(loop_: &Value, sag: f64) -> Value {
    let arr = jv::arr(Some(loop_));
    let n = arr.len();
    let mut out: Vec<Value> = Vec::new();
    for i in 0..n {
        let p = &arr[i];
        let q = &arr[(i + 1) % n];
        let (x, y) = (g(p, "x"), g(p, "y"));
        let b_raw = g(p, "b");
        let b = if b_raw.is_nan() { 0.0 } else { b_raw };
        out.push(jv::obj(vec![("x", jv::num(x)), ("y", jv::num(y))]));
        if b == 0.0 || n < 2 {
            continue;
        }
        let th = 4.0 * js::atan(b);
        let ch = js::hypot2(g(q, "x") - x, g(q, "y") - y);
        if ch < 1e-12 {
            continue;
        }
        let r = ch / (2.0 * js::sin(th.abs() / 2.0));
        let inside = 1.0 - js::min(sag, r) / r;
        let clamped = js::max(-1.0, js::min(1.0, inside));
        let steps_f = (th.abs() / (2.0 * js::acos(clamped))).ceil();
        let steps = if steps_f.is_nan() { 0i64 } else { js::max(1.0, steps_f) as i64 };
        let mx = (x + g(q, "x")) / 2.0;
        let my = (y + g(q, "y")) / 2.0;
        let ux = (g(q, "x") - x) / ch;
        let uy = (g(q, "y") - y) / ch;
        let d = r
            * js::cos(th / 2.0)
            * if th > 0.0 {
                1.0
            } else if th < 0.0 {
                -1.0
            } else {
                0.0
            };
        let cx = mx - uy * d;
        let cy = my + ux * d;
        let a0 = js::atan2(y - cy, x - cx);
        for k in 1..steps {
            let a = a0 + th * (k as f64) / (steps as f64);
            out.push(jv::obj(vec![("x", jv::num(cx + r * js::cos(a))), ("y", jv::num(cy + r * js::sin(a)))]));
        }
    }
    Value::Array(out)
}

/// `loopArea(loop)`: signed area of a loop (bulges included exactly).
pub fn loop_area(loop_: &Value) -> f64 {
    let arr = jv::arr(Some(loop_));
    let n = arr.len();
    let mut a = 0.0f64;
    for i in 0..n {
        let p = &arr[i];
        let q = &arr[(i + 1) % n];
        let (px, py) = (g(p, "x"), g(p, "y"));
        let (qx, qy) = (g(q, "x"), g(q, "y"));
        a += px * qy - qx * py;
        let b_raw = g(p, "b");
        let b = if b_raw.is_nan() { 0.0 } else { b_raw };
        if b != 0.0 {
            let th = 4.0 * js::atan(b);
            let ch = js::hypot2(qx - px, qy - py);
            if ch > 1e-12 {
                let r = ch / (2.0 * js::sin(th.abs() / 2.0));
                let sgn = if th > 0.0 {
                    1.0
                } else if th < 0.0 {
                    -1.0
                } else {
                    0.0
                };
                a += sgn * r * r * (th.abs() - js::sin(th.abs()));
            }
        }
    }
    a / 2.0
}

/// `regionArea(loops)`: a part's area — its outline less its holes.
pub fn region_area(loops: &Value) -> f64 {
    let mut s = 0.0f64;
    for (i, l) in jv::arr(Some(loops)).iter().enumerate() {
        let a = loop_area(l).abs();
        s += if i == 0 { a } else { -a };
    }
    s
}

/// The default flattening sag of `flatten(loop)`.
pub const DEFAULT_SAG: f64 = 0.05;

// ---------------------------------------------------------------- DXF in

type P2 = [f64; 2];

/// `inRegion(p, polys)`: the even-odd test of a point against polygons.
fn in_region(p: P2, polys: &[Vec<P2>]) -> bool {
    let mut inside = false;
    for pl in polys {
        let n = pl.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            let (a, b) = (pl[i], pl[j]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

fn pt_xyb(x: f64, y: f64, b: f64) -> Value {
    jv::obj(vec![("x", jv::num(x)), ("y", jv::num(y)), ("b", jv::num(b))])
}

/// `circleLoop(c, r)`: a circle as two half arcs.
fn circle_loop(c: P2, r: f64) -> Vec<Value> {
    vec![pt_xyb(c[0] + r, c[1], 1.0), pt_xyb(c[0] - r, c[1], 1.0)]
}

/// A piece `{a, b, bulge}` of a drawing, before it is chained into loops.
#[derive(Clone, Copy, Debug)]
struct Piece {
    a: P2,
    b: P2,
    bulge: f64,
}

fn or0(v: f64) -> f64 {
    if v.is_nan() || v == 0.0 { 0.0 } else { v }
}

/// `chain(pieces, tol)`: pieces → closed loops with bulges, ends joined within `tol` → `(loops, number left open)`.
fn chain(pieces: &[Piece], tol: f64) -> (Vec<Vec<Value>>, usize) {
    let mut loops: Vec<Vec<Value>> = Vec::new();
    let mut open = 0usize;
    let mut left: Vec<Piece> = pieces.to_vec();
    let near = |p: P2, q: P2| js::hypot2(p[0] - q[0], p[1] - q[1]) <= tol * 1.5;
    while !left.is_empty() {
        let first = left.remove(0);
        let mut pts = vec![pt_xyb(first.a[0], first.a[1], or0(first.bulge))];
        let mut cur = first.b;
        let mut used: Vec<usize> = Vec::new();
        for _ in 0..100000 {
            if near(cur, first.a) {
                break;
            }
            let mut hit: Option<(usize, bool)> = None;
            for (i, s) in left.iter().enumerate() {
                if used.contains(&i) {
                    continue;
                }
                if near(s.a, cur) {
                    hit = Some((i, false));
                    break;
                } else if near(s.b, cur) {
                    hit = Some((i, true));
                    break;
                }
            }
            let Some((h, flip)) = hit else { break };
            used.push(h);
            let s = left[h];
            pts.push(pt_xyb(cur[0], cur[1], if flip { -or0(s.bulge) } else { or0(s.bulge) }));
            cur = if flip { s.a } else { s.b };
        }
        used.sort_unstable_by(|a, b| b.cmp(a));
        for i in used {
            left.remove(i);
        }
        if near(cur, first.a) && pts.len() >= 2 {
            loops.push(pts);
        } else {
            open += 1;
        }
    }
    (loops, open)
}

/// `partsFromLoops(loops)`: loops → parts: an outline and the holes directly inside it (even depth = an outline).
pub fn parts_from_loops(loops: &[Vec<Value>]) -> Vec<Vec<Vec<Value>>> {
    struct Item {
        l: Vec<Value>,
        poly: Vec<P2>,
        area: f64,
        depth: usize,
        parent: Option<usize>,
    }
    let mut items: Vec<Item> = loops
        .iter()
        .map(|l| {
            let lv = Value::Array(l.clone());
            let poly: Vec<P2> = jv::arr(Some(&flatten(&lv, 1e-3))).iter().map(|p| [g(p, "x"), g(p, "y")]).collect();
            Item { l: l.clone(), poly, area: loop_area(&lv).abs(), depth: 0, parent: None }
        })
        .filter(|x| x.area > 1e-12)
        .collect();
    items.sort_by(|a, b| b.area.partial_cmp(&a.area).unwrap_or(std::cmp::Ordering::Equal));
    for i in 0..items.len() {
        let (mut depth, mut parent) = (0usize, None::<usize>);
        for o in 0..items.len() {
            if o == i || items[o].area <= items[i].area {
                continue;
            }
            let poly = &items[i].poly;
            let (p0, pm) = (poly[0], poly[poly.len() / 2]);
            let one = std::slice::from_ref(&items[o].poly);
            if in_region(p0, one) && in_region(pm, one) {
                depth += 1;
                if parent.is_none_or(|q| items[o].area < items[q].area) {
                    parent = Some(o);
                }
            }
        }
        items[i].depth = depth;
        items[i].parent = parent;
    }
    let mut parts: Vec<Vec<Vec<Value>>> = Vec::new();
    let mut part_of: Vec<Option<usize>> = vec![None; items.len()];
    for (i, it) in items.iter().enumerate() {
        if it.depth % 2 == 0 {
            part_of[i] = Some(parts.len());
            parts.push(vec![it.l.clone()]);
        }
    }
    for it in &items {
        if it.depth % 2 == 1 {
            if let Some(pp) = it.parent.and_then(|q| part_of[q]) {
                parts[pp].push(it.l.clone());
            }
        }
    }
    parts
}

/// What `readOutlines` answers: the parts (each a list of loops, the outline first), the units, the notes.
#[derive(Clone, Debug, Default)]
pub struct Outlines {
    pub parts: Vec<Vec<Vec<Value>>>,
    pub units: String,
    pub notes: Vec<String>,
}

/// `parseInt(s, 10)`; None = NaN.
fn parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let v: i64 = digits.parse().ok()?;
    Some(if neg { -v } else { v })
}

/// `Number(s)` for a DXF value text.
fn number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    (v.trunc().rem_euclid(4294967296.0) as u64 as u32) as i32
}

fn dxf_pairs(text: &str) -> Vec<(i64, String)> {
    let lines: Vec<&str> = text.split("\r\n").flat_map(|l| l.split(['\r', '\n'])).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        match parse_int(lines[i]) {
            Some(c) => out.push((c, lines[i + 1].trim().to_string())),
            None => return out,
        }
        i += 2;
    }
    out
}

struct Ent {
    ty: String,
    g: Vec<(i64, String)>,
}

fn gnum(g: &[(i64, String)], c: i64, d: f64) -> f64 {
    g.iter().find(|x| x.0 == c).map_or(d, |f| number(&f.1))
}

/// `readOutlines(text, {skipLayers})`: closed outlines in an ASCII DXF (blocks are not exploded).
pub fn read_outlines(text: &str, skip_layers: &[&str]) -> Outlines {
    use std::f64::consts::PI;
    let skip: Vec<String> = skip_layers.iter().map(|l| l.to_uppercase()).collect();
    let pairs = dxf_pairs(text);
    let mut notes: Vec<String> = Vec::new();
    let mut units = String::new();
    for i in 0..pairs.len().saturating_sub(1) {
        if pairs[i].0 == 9 && pairs[i].1 == "$INSUNITS" {
            let u = number(&pairs[i + 1].1);
            units = if u == 1.0 {
                "in"
            } else if u == 4.0 {
                "mm"
            } else if u == 5.0 {
                "cm"
            } else if u == 6.0 {
                "m"
            } else {
                ""
            }
            .to_string();
        }
    }
    let start = (0..pairs.len()).find(|&k| pairs[k].0 == 2 && pairs[k].1 == "ENTITIES" && k > 0 && pairs[k - 1].1 == "SECTION");
    let Some(start) = start else {
        return Outlines { parts: Vec::new(), units, notes: vec!["no_entities".to_string()] };
    };
    let mut ents: Vec<Ent> = Vec::new();
    let mut cur: Option<Ent> = None;
    for (c, v) in pairs.iter().skip(start + 1) {
        if *c == 0 {
            if let Some(e) = cur.take() {
                ents.push(e);
            }
            if v == "ENDSEC" {
                break;
            }
            cur = Some(Ent { ty: v.clone(), g: Vec::new() });
            continue;
        }
        if let Some(e) = cur.as_mut() {
            e.g.push((*c, v.clone()));
        }
    }
    let mut loops: Vec<Vec<Value>> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut skipped: Vec<(String, usize)> = Vec::new();
    let mut bump = |ty: &str, skipped: &mut Vec<(String, usize)>| match skipped.iter_mut().find(|x| x.0 == ty) {
        Some(x) => x.1 += 1,
        None => skipped.push((ty.to_string(), 1)),
    };
    let layer_of = |e: &Ent| e.g.iter().find(|x| x.0 == 8).map_or("0".to_string(), |x| x.1.clone()).to_uppercase();
    let polyline_pieces = |pts: &[(f64, f64, f64)], pieces: &mut Vec<Piece>| {
        for m in 0..pts.len().saturating_sub(1) {
            pieces.push(Piece { a: [pts[m].0, pts[m].1], b: [pts[m + 1].0, pts[m + 1].1], bulge: pts[m].2 });
        }
    };
    let as_loop = |pts: &[(f64, f64, f64)]| -> Vec<Value> { pts.iter().map(|p| pt_xyb(p.0, p.1, p.2)).collect() };
    let mut k = 0;
    while k < ents.len() {
        let e = &ents[k];
        if !skip.is_empty() && e.ty != "VERTEX" && e.ty != "SEQEND" && skip.contains(&layer_of(e)) {
            if e.ty == "POLYLINE" {
                while ents.get(k + 1).is_some_and(|n| n.ty == "VERTEX" || n.ty == "SEQEND") {
                    k += 1;
                }
            }
            k += 1;
            continue;
        }
        match e.ty.as_str() {
            "LWPOLYLINE" => {
                let mut pts: Vec<(f64, f64, f64)> = Vec::new();
                for (c, v) in &e.g {
                    if *c == 10 {
                        pts.push((number(v), 0.0, 0.0));
                    } else if *c == 20 && !pts.is_empty() {
                        let l = pts.len() - 1;
                        pts[l].1 = number(v);
                    } else if *c == 42 && !pts.is_empty() {
                        let l = pts.len() - 1;
                        pts[l].2 = number(v);
                    }
                }
                let closed = (to_int32(gnum(&e.g, 70, 0.0)) & 1) == 1;
                if closed && pts.len() >= 2 {
                    loops.push(as_loop(&pts));
                } else {
                    polyline_pieces(&pts, &mut pieces);
                }
            }
            "POLYLINE" => {
                let flags = to_int32(gnum(&e.g, 70, 0.0));
                let mut pts: Vec<(f64, f64, f64)> = Vec::new();
                while ents.get(k + 1).is_some_and(|n| n.ty == "VERTEX") {
                    k += 1;
                    let gv = &ents[k].g;
                    if to_int32(gnum(gv, 70, 0.0)) & 16 != 0 {
                        continue;
                    }
                    pts.push((gnum(gv, 10, 0.0), gnum(gv, 20, 0.0), gnum(gv, 42, 0.0)));
                }
                if ents.get(k + 1).is_some_and(|n| n.ty == "SEQEND") {
                    k += 1;
                }
                if flags & (16 | 64) != 0 {
                    bump("POLYLINE", &mut skipped);
                    k += 1;
                    continue;
                }
                if (flags & 1) != 0 && pts.len() >= 2 {
                    loops.push(as_loop(&pts));
                } else {
                    polyline_pieces(&pts, &mut pieces);
                }
            }
            "CIRCLE" => loops.push(circle_loop([gnum(&e.g, 10, 0.0), gnum(&e.g, 20, 0.0)], gnum(&e.g, 40, 0.0))),
            "LINE" => pieces.push(Piece {
                a: [gnum(&e.g, 10, 0.0), gnum(&e.g, 20, 0.0)],
                b: [gnum(&e.g, 11, 0.0), gnum(&e.g, 21, 0.0)],
                bulge: 0.0,
            }),
            "ARC" => {
                let c = [gnum(&e.g, 10, 0.0), gnum(&e.g, 20, 0.0)];
                let (r, a0, a1) = (gnum(&e.g, 40, 0.0), gnum(&e.g, 50, 0.0), gnum(&e.g, 51, 0.0));
                let mut sw = (((a1 - a0) % 360.0) + 360.0) % 360.0;
                if sw < 1e-9 {
                    sw = 360.0;
                }
                let pt = |deg: f64| [c[0] + r * js::cos((deg * PI) / 180.0), c[1] + r * js::sin((deg * PI) / 180.0)];
                if sw >= 360.0 - 1e-9 {
                    loops.push(circle_loop(c, r));
                } else {
                    pieces.push(Piece { a: pt(a0), b: pt(a0 + sw), bulge: js::tan(((sw * PI) / 180.0) / 4.0) });
                }
            }
            "ELLIPSE" => {
                let c = [gnum(&e.g, 10, 0.0), gnum(&e.g, 20, 0.0)];
                let (mx, my, ratio) = (gnum(&e.g, 11, 0.0), gnum(&e.g, 21, 0.0), gnum(&e.g, 40, 1.0));
                let (s0, s1) = (gnum(&e.g, 41, 0.0), gnum(&e.g, 42, 2.0 * PI));
                let l = js::hypot2(mx, my);
                let lz = if l == 0.0 { 1.0 } else { l };
                let (ux, uy) = (mx / lz, my / lz);
                let mut sw = s1 - s0;
                if sw <= 0.0 {
                    sw += 2.0 * PI;
                }
                let n = js::max(8.0, (sw / ((2.0 * PI) / 96.0)).ceil()) as usize;
                let mut pts: Vec<P2> = Vec::new();
                for m in 0..=n {
                    let a = s0 + (sw * m as f64) / n as f64;
                    let (ex, ey) = (l * js::cos(a), l * ratio * js::sin(a));
                    pts.push([c[0] + ux * ex - uy * ey, c[1] + uy * ex + ux * ey]);
                }
                if (sw - 2.0 * PI).abs() < 1e-9 {
                    loops.push(pts[..pts.len() - 1].iter().map(|p| pt_xyb(p[0], p[1], 0.0)).collect());
                } else {
                    for m in 0..pts.len() - 1 {
                        pieces.push(Piece { a: pts[m], b: pts[m + 1], bulge: 0.0 });
                    }
                }
            }
            "VERTEX" | "SEQEND" => {}
            other => bump(other, &mut skipped),
        }
        k += 1;
    }
    let mut ext = 0.0_f64;
    for p in &pieces {
        ext = js::max(ext, js::max(js::max(p.a[0].abs(), p.a[1].abs()), js::max(p.b[0].abs(), p.b[1].abs())));
    }
    let (ch_loops, ch_open) = chain(&pieces, js::max(1e-6, ext * 1e-7));
    if ch_open > 0 {
        notes.push(format!("open:{ch_open}"));
    }
    for (k, n) in &skipped {
        notes.push(format!("skipped:{k}:{n}"));
    }
    loops.extend(ch_loops);
    Outlines { parts: parts_from_loops(&loops), units, notes }
}
