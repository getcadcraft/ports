//! nc1.js of 0.17.0, the writing half: `writeNc1` (a rolled part as the straight bar, bends, edge preparations, slots, mitred I-shapes, countersink and
//! preparation notes, and the markings: the plates welded on as KO blocks and the part mark as SI), `ncRefusal`, and the places the markings take from the
//! built model (`ncOutlines`, `markOutlines`). `crate::nc1` keeps the earlier writer for the files it was made for.

use crate::nc1::{NcInfo, txt};
use cc_detail::build::{Built, Part, part_json};
use cc_detail::cope::{Cope, fillet_loop, push_notch};
use cc_detail::curve::{RollData, arc_between, roll_data};
use cc_detail::geom::to_local;
use cc_detail::i18n::{F, t, t0};
use cc_detail::js::{hypot, max, min, num_to_string, round, to_fixed};
use cc_detail::state::Cut;
use serde_json::Value;

type P3 = [f64; 3];
const SIGN_H: f64 = 10.0;
const STEEL_KG_PER_M3: f64 = cc_detail::sections::STEEL_DENSITY;

fn f2(v: f64) -> String {
    crate::num::fixed(if v.abs() < 0.005 { 0.0 } else { v }, 2)
}
fn pad(s: &str) -> String {
    let len = s.encode_utf16().count();
    if len >= 12 { s.to_string() } else { format!("{}{s}", " ".repeat(12 - len)) }
}
/// `tenth(v)`.
pub fn tenth(v: f64) -> String {
    num_to_string(round(v * 10.0) / 10.0)
}
fn cope_of(c: &Cut) -> Cope {
    Cope { length: c.length, depth: c.depth, depth_in: c.depth_in, r: c.r }
}
fn cope_in(c: &Cut) -> f64 {
    cc_detail::cope::cope_in(&cope_of(c))
}

/// `ncRefusal(part)`: None if the part can go to an NC file, else the reason.
pub fn nc_refusal_017(part: &Part) -> Option<String> {
    let k = part.profile.kind.as_str();
    let prof = || F::from(part.profile_name.as_str());
    if (k == "L" || k == "CHS") && part.cuts.iter().any(|c| c.kind == "cope") {
        return Some(t(
            "nc.refusal.cope",
            &[("profile", prof()), ("kind", F::from(t0(if k == "L" { "nc.kind.l" } else { "nc.kind.chs" })))],
        ));
    }
    if part.end_cuts.is_some() && k != "I" {
        return Some(t("nc.refusal.endcut", &[("profile", prof())]));
    }
    // a round tube's holes would need their places unrolled on the tube (not written yet)
    if k == "CHS" && !part.holes.is_empty() {
        return Some(t("nc.refusal.tube-holes", &[("profile", prof())]));
    }
    let known = matches!(k, "I" | "C" | "L" | "RHS" | "CHS" | "PL");
    if known && part.holes.iter().any(|h| cc_detail::profiles::misses_steel(&part.profile, &h.face)) {
        return Some(t("nc.refusal.hole-face", &[("profile", prof())]));
    }
    if known {
        return None;
    }
    Some(t("nc.refusal.profile", &[("profile", prof())]))
}

/// A bent plate's bends in as many of the ST block's text lines as `room` leaves (50 characters each); what has no room is counted at the end.
fn bend_lines(bends: &[cc_detail::bend::Bend], room: usize) -> Vec<String> {
    let each: Vec<String> = bends
        .iter()
        .map(|q| {
            format!(
                "{} {}{} R{}",
                num_to_string(round(q.at)),
                if q.angle > 0.0 { "+" } else { "-" },
                tenth(q.angle.abs()),
                tenth(q.r.unwrap_or(f64::NAN))
            )
        })
        .collect();
    let line = |list: &[String], more: usize| -> String {
        let mut s = t("nc1.bends", &[("list", F::from(list.join("; ").as_str()))]);
        if more > 0 {
            s.push(' ');
            s.push_str(&t("nc1.bends.more", &[("n", F::N(more as f64))]));
        }
        s
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < each.len() && out.len() < room {
        let last = out.len() + 1 == room;
        let mut n = 1;
        while i + n < each.len() && line(&each[i..i + n + 1], if last { each.len() - i - n - 1 } else { 0 }).encode_utf16().count() <= 50 {
            n += 1;
        }
        out.push(line(&each[i..i + n], if last { each.len() - i - n } else { 0 }));
        i += n;
    }
    out
}

/// The web's outline with copes notched, y up from the side at v = -h/2 (counter-clockwise). x0(y) / x1(y): where the start / end face is at height y.
fn web_outline(l: f64, h: f64, copes: &[&Cut], x0: &dyn Fn(f64) -> f64, x1: &dyn Fn(f64) -> f64) -> Vec<P3> {
    let cs = |end: &str, side: &str| copes.iter().find(|c| c.end == end && c.side == side).copied();
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut rr: Vec<f64> = Vec::new();
    let (bs, be, te, ts) = (cs("start", "bottom"), cs("end", "bottom"), cs("end", "top"), cs("start", "top"));
    let one = |q: [f64; 2], pts: &mut Vec<[f64; 2]>, rr: &mut Vec<f64>| {
        pts.push(q);
        rr.push(0.0);
    };
    if let Some(c) = bs {
        push_notch(&mut pts, &mut rr, &cope_of(c), [0.0, c.depth], [c.length, cope_in(c)], [c.length, 0.0]);
    } else {
        one([x0(0.0), 0.0], &mut pts, &mut rr);
    }
    if let Some(c) = be {
        push_notch(&mut pts, &mut rr, &cope_of(c), [l - c.length, 0.0], [l - c.length, cope_in(c)], [l, c.depth]);
    } else {
        one([x1(0.0), 0.0], &mut pts, &mut rr);
    }
    if let Some(c) = te {
        push_notch(&mut pts, &mut rr, &cope_of(c), [l, h - c.depth], [l - c.length, h - cope_in(c)], [l - c.length, h]);
    } else {
        one([x1(h), h], &mut pts, &mut rr);
    }
    if let Some(c) = ts {
        push_notch(&mut pts, &mut rr, &cope_of(c), [c.length, h], [c.length, h - cope_in(c)], [0.0, h - c.depth]);
    } else {
        one([x0(h), h], &mut pts, &mut rr);
    }
    // a cope's inside corner with its radius: [x, y, bulge]
    fillet_loop(&pts, Some(&rr)).iter().map(|q| [q[0], q[1], q.get(2).copied().unwrap_or(0.0)]).collect()
}
/// The web outline seen from the other face (y -> h - y), walked the other way so it is counter-clockwise again; the arcs go with their edges.
fn flipped(pts: &[P3], h: f64) -> Vec<P3> {
    let n = pts.len();
    (0..n)
        .map(|j| {
            let q = pts[n - 1 - j];
            let k = pts[(2 * n - 2 - j) % n][2];
            [q[0], h - q[1], k]
        })
        .collect()
}
/// [x0, x1] of a flange (or wall) of thickness t after the copes on its side.
fn flange_span(l: f64, copes: &[&Cut], side: &str, tk: f64) -> (f64, f64) {
    let a = copes.iter().find(|c| c.end == "start" && c.side == side);
    let b = copes.iter().find(|c| c.end == "end" && c.side == side);
    (
        match a {
            Some(c) if min(c.depth, cope_in(c)) >= tk => c.length,
            _ => 0.0,
        },
        match b {
            Some(c) if min(c.depth, cope_in(c)) >= tk => l - c.length,
            _ => l,
        },
    )
}
/// A rolled part's text lines: the radius and the axis, and a face of the file that is on the outside of the bend or inside it (a round tube has none).
fn roll_notes(kind: &str, r: Option<&RollData>) -> Vec<String> {
    let Some(r) = r else { return vec![] };
    let (face, out) = if r.axis == "weak" {
        (if kind == "L" { "u" } else { "v" }, r.side < 0.0)
    } else if kind == "L" {
        ("v", r.side < 0.0)
    } else {
        (if kind == "C" { "u" } else { "o" }, r.side > 0.0)
    };
    let mut v = vec![t("nc1.roll", &[("r", F::N(r.r)), ("axis", F::from(t0(&format!("nc1.roll.{}", r.axis))))])];
    if kind != "CHS" {
        v.push(t(if out { "nc1.roll.out" } else { "nc1.roll.in" }, &[("face", F::from(face))]));
    }
    v
}
/// The part as the JSON the plate and preparation functions read: the profile as its record and the preparations on it.
fn part_value(p: &Part) -> Value {
    let mut v = part_json(p);
    if let Value::Object(m) = &mut v {
        m.insert("profile".into(), cc_detail::profiles::profile_json(&p.profile, false));
        if !p.shaped.preps.is_empty() {
            m.insert("preps".into(), Value::Array(p.shaped.preps.clone()));
        }
    }
    v
}
/// `straight(part)`: a rolled part as the straight bar the saw cuts, at its developed length (holes and copes carried along the arc).
pub fn straight(part: &Part) -> (Part, Option<RollData>) {
    let Some(c) = &part.shaped.curve else { return (part.clone(), None) };
    let sx = |x: f64| arc_between(c, 0.0, x);
    let mut q = part.clone();
    q.length = c.dev;
    q.frame.len = c.dev;
    for h in &mut q.holes {
        h.x = sx(h.x);
    }
    for k in &mut q.cuts {
        if k.kind == "cope" {
            k.length = if k.end == "start" { sx(k.length) } else { c.dev - sx(part.length - k.length) };
        }
    }
    if let Some(e) = &mut q.end_cuts
        && let Some(f) = &mut e.end
    {
        f.x0 += c.dev - part.length;
    }
    (q, roll_data(part.length, Some(c)))
}

/// A place on a face of an I-shape the markings take: where a plate welded on sits, in the file's x, y.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub face: char,
    pub pts: Vec<[f64; 2]>,
}
/// `info` of `writeNc1`: the order, mark, count and phase, and for the markings `sign` (write the part mark, SI), `outlines` (KO, from [`mark_outlines`]) and
/// `under` (outlines not written, which the part mark keeps clear of all the same).
pub struct NcInfo017 {
    pub base: NcInfo,
    pub sign: bool,
    pub outlines: Vec<Outline>,
    pub under: Vec<Outline>,
}

fn box_of(pts: &[[f64; 2]]) -> [f64; 4] {
    [
        pts.iter().fold(f64::INFINITY, |m, q| min(m, q[0])),
        pts.iter().fold(f64::INFINITY, |m, q| min(m, q[1])),
        pts.iter().fold(f64::NEG_INFINITY, |m, q| max(m, q[0])),
        pts.iter().fold(f64::NEG_INFINITY, |m, q| max(m, q[1])),
    ]
}
fn meet(a: &[f64; 4], b: &[f64; 4], gap: f64) -> bool {
    a[0] < b[2] + gap && a[2] > b[0] - gap && a[1] < b[3] + gap && a[3] > b[1] - gap
}
/// Is point (x, y) inside the loops (an outer one and its cutouts)?
fn inside(loops: &[Vec<P3>], x: f64, y: f64) -> bool {
    let mut odd = false;
    for l in loops {
        let n = l.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            if (l[i][1] > y) != (l[j][1] > y) && x < (l[j][0] - l[i][0]) * (y - l[i][1]) / (l[j][1] - l[i][1]) + l[i][0] {
                odd = !odd;
            }
            j = i;
        }
    }
    odd
}
/// The part of a loop inside the box [x0, y0, x1, y1].
fn clip_to(pts: &[[f64; 2]], b: [f64; 4]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = pts.to_vec();
    for (i, lim, s) in [(0usize, b[0], 1.0), (0, b[2], -1.0), (1, b[1], 1.0), (1, b[3], -1.0)] {
        let from = std::mem::take(&mut out);
        for k in 0..from.len() {
            let (a, c) = (from[k], from[(k + 1) % from.len()]);
            let (da, db) = (s * (a[i] - lim), s * (c[i] - lim));
            if da >= 0.0 {
                out.push(a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                let q = da / (da - db);
                let mut p = [a[0] + (c[0] - a[0]) * q, a[1] + (c[1] - a[1]) * q];
                p[i] = lim;
                out.push(p);
            }
        }
    }
    out
}
/// Does an edge of the loop pass through the box?
fn crosses(l: &[P3], b: &[f64; 4]) -> bool {
    l.iter().enumerate().any(|(i, a)| {
        let c = l[(i + 1) % l.len()];
        let (mut t0, mut t1) = (0.0, 1.0);
        for (j, lo, hi) in [(0usize, b[0], b[2]), (1, b[1], b[3])] {
            let d = c[j] - a[j];
            if d.abs() < 1e-9 {
                if a[j] <= lo || a[j] >= hi {
                    return false;
                }
            } else {
                let (u, v) = ((lo - a[j]) / d, (hi - a[j]) / d);
                t0 = max(t0, min(u, v));
                t1 = min(t1, max(u, v));
            }
        }
        t1 - t0 > 1e-9
    })
}
/// Where the part mark's lower left corner goes on the front face: [x, y], w = the text's width; None when there is no room.
fn sign_place(part: &Part, w: f64, loops: &[Vec<P3>], busy: &[[f64; 4]]) -> Option<[f64; 2]> {
    let p = &part.profile;
    let k = p.kind.as_str();
    let hh = match k {
        "I" | "C" => p.d(),
        "RHS" => p.h.unwrap_or(f64::NAN),
        "CHS" => p.big_d(),
        _ => p.b(),
    };
    // the flat of the face: off the flanges and fillets, the corners of a tube, an angle's other leg; a round tube only along its middle
    let flat = match k {
        "I" | "C" => p.tf() + p.r_or0(),
        "RHS" => {
            let ro = p.ro();
            if ro != 0.0 && !ro.is_nan() { ro } else { p.t() }
        }
        "L" => p.t(),
        _ => 1.0,
    };
    let free = |x: f64, y: f64| -> bool {
        let b = [x, y, x + w, y + SIGN_H];
        let c = [x - 1.0, y - 1.0, x + w + 1.0, y + SIGN_H + 1.0]; // 1 mm to the steel's edge, 5 to anything on it
        y >= flat
            && b[3] <= hh - (if k == "L" { 1.0 } else { flat })
            && inside(loops, x, y)
            && !loops.iter().any(|l| crosses(l, &c))
            && !busy.iter().any(|q| meet(&b, q, 5.0))
    };
    let fs: &[f64] = if k == "CHS" { &[0.5] } else { &[0.5, 0.3, 0.7] };
    for f in fs {
        let y = hh * f - SIGN_H / 2.0;
        let mut x = 20.0;
        while x + w <= part.length {
            if free(x, y) {
                return Some([x, y]);
            }
            x += 5.0;
        }
        for x in [15.0, 10.0, 5.0, 2.0] {
            if free(x, y) {
                return Some([x, y]);
            }
        }
    }
    None
}

/// `writeNc1(part, info)` of 0.17.
pub fn write_nc1_017(part0: &Part, info: &NcInfo017) -> String {
    let (part, rolled) = straight(part0);
    let (p, l) = (&part.profile, part.length);
    let k = p.kind.as_str();
    let is_plate = k == "PL";
    let base = &info.base;
    let mut lines: Vec<String> = vec!["ST".into(), format!("** DetailCraft {}.nc1", txt(&base.mark))];
    let field = |lines: &mut Vec<String>, v: &str| lines.push(format!("  {v}"));
    field(&mut lines, &txt(&base.order));
    field(&mut lines, &txt(&base.mark));
    field(&mut lines, &txt(if base.phase.is_empty() { "1" } else { &base.phase }));
    field(&mut lines, &txt(&base.mark));
    field(&mut lines, &txt(&part.material));
    field(&mut lines, &base.count);
    let prof = if is_plate { format!("PL{}*{}", num_to_string(p.t()), num_to_string(p.b())) } else { part.profile_name.clone() };
    field(&mut lines, &txt(&prof));
    field(
        &mut lines,
        match k {
            "I" => "I",
            "C" => "U",
            "L" => "L",
            "RHS" => "M",
            "CHS" => "RO",
            "PL" => "B",
            _ => "undefined",
        },
    );
    let per = p.perimeter / 1000.0;
    let nums: [f64; 8] = if is_plate {
        [l, p.b(), 0.0, 0.0, p.t(), 0.0, p.t() * STEEL_KG_PER_M3 / 1000.0, 2.0]
    } else if k == "L" {
        [l, p.b(), p.h.unwrap_or(p.b()), p.t(), p.t(), 0.0, p.mass, per]
    } else if k == "RHS" {
        [l, p.h.unwrap_or(f64::NAN), p.b(), p.t(), p.t(), p.ro(), p.mass, per]
    } else if k == "CHS" {
        [l, p.big_d(), p.big_d(), p.t(), p.t(), 0.0, p.mass, per]
    } else {
        [l, p.d(), p.bf(), p.tf(), p.tw(), p.r_or0(), p.mass, per]
    };
    for n in nums {
        lines.push(pad(&f2(n)));
    }
    // skew cuts (mitres): web on the front face (y = v + h/2: -atan(dx/dy)), flange on the bottom face (y = bf/2 - u: +atan(ku))
    let ec = if k == "I" { part.end_cuts.as_ref() } else { None };
    let ang = |c: Option<&cc_detail::build::Face>, web: bool| -> f64 {
        match c {
            None => 0.0,
            Some(c) => (if web { -1.0 } else { 1.0 }) * cc_detail::js::atan(if web { c.kv } else { c.ku }) * 180.0 / std::f64::consts::PI,
        }
    };
    let skew = match ec {
        Some(e) => [ang(e.start.as_ref(), true), ang(e.end.as_ref(), true), ang(e.start.as_ref(), false), ang(e.end.as_ref(), false)],
        None => [0.0; 4],
    };
    for a in skew {
        lines.push(pad(&to_fixed(if a.abs() < 0.000005 { 0.0 } else { a }, 5)));
    }
    // the four free text lines of ST: edge preparations and countersinks as plain text (FX.1153/FX.1154), else '-'
    let pj = part_value(&part);
    let prep_notes = cc_detail::prep::nc_note_lines(&pj, Some(&Value::from(base.mark.as_str())));
    let mut notes: Vec<String> = roll_notes(k, rolled.as_ref());
    if let Some(b) = &part.shaped.bends {
        notes.extend(bend_lines(
            &b.layout.bends.iter().map(|x| cc_detail::bend::Bend { at: x.at, angle: x.angle, r: Some(x.r) }).collect::<Vec<_>>(),
            max(1.0, 4.0 - prep_notes.len() as f64) as usize,
        ));
    }
    notes.extend(prep_notes);
    for i in 0..4 {
        match notes.get(i) {
            Some(n) if !n.is_empty() => field(&mut lines, &txt(n)),
            _ => field(&mut lines, "-"),
        }
    }
    let prep_v = if is_plate { cc_detail::prep::nc_prep_values(&pj) } else { Default::default() };

    // outer contours
    let mut front: Vec<Vec<P3>> = Vec::new(); // the front face's contours, tessellated: the steel the part mark goes on
    let ak = |lines: &mut Vec<String>, front: &mut Vec<Vec<P3>>, face: &str, pts: &[P3]| {
        if face == "v" {
            front.push(pts.to_vec());
        }
        lines.push("AK".into());
        let n = pts.len();
        for i in 0..=n {
            let q = pts[i % n];
            let nx = pts[(i + 1) % n];
            let rad = if i < n && q[2] != 0.0 { cc_detail::plate_shape::radius_of([q[0], q[1]], [nx[0], nx[1]], q[2]) } else { 0.0 };
            lines.push(format!("  {face}{}{}{}", pad(&f2(q[0])), pad(&f2(q[1])), pad(&f2(rad))));
        }
    };
    let copes: Vec<&Cut> = part.cuts.iter().filter(|c| c.kind == "cope").collect();
    let rect = |lines: &mut Vec<String>, front: &mut Vec<Vec<P3>>, face: &str, x0: f64, x1: f64, w: f64| {
        ak(lines, front, face, &[[x0, 0.0, 0.0], [x1, 0.0, 0.0], [x1, w, 0.0], [x0, w, 0.0]]);
    };
    let sq0 = |_: f64| 0.0;
    let sq1 = |_: f64| l;
    if is_plate && (part.outline.is_some() || !prep_v.is_empty()) {
        // FX.852: the true contour, y from the -u edge. A row's radius is the arc from that point to the next, + counter-clockwise
        let o: Value = part.outline.clone().unwrap_or_else(|| cc_detail::plate_shape::rect_outline(l, p.b()));
        let outer = o.get("pts").cloned().unwrap_or(Value::Null);
        let inner: Vec<Value> = part.outline.as_ref().and_then(|x| x.get("inner")).and_then(Value::as_array).cloned().unwrap_or_default();
        let half = p.b() / 2.0;
        let contour = |lines: &mut Vec<String>, typ: &str, loop_v: &[P3]| {
            lines.push(typ.into());
            let n = loop_v.len();
            for i in 0..=n {
                let (a, b) = (loop_v[i % n], loop_v[(i + 1) % n]);
                let rad = if i < n { cc_detail::plate_shape::radius_of([a[0], a[1]], [b[0], b[1]], a[2]) } else { 0.0 };
                let prep = if typ == "AK" && i < n { prep_v.get(&i) } else { None };
                let mut row = format!("  v{}{}{}", pad(&f2(a[0])), pad(&f2(a[1] + half)), pad(&f2(rad)));
                if let Some(Value::Array(vs)) = prep {
                    for v in vs {
                        row.push_str(&pad(&f2(v.as_f64().unwrap_or(f64::NAN))));
                    }
                }
                lines.push(row);
            }
        };
        let to_pts = |v: &Value| -> Vec<P3> {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|q| {
                    let a = q.as_array()?;
                    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2).and_then(Value::as_f64).unwrap_or(0.0)])
                })
                .collect()
        };
        for lp in std::iter::once(&outer).chain(inner.iter()) {
            front.push(cc_detail::plate_shape::tessellate_loop(lp, 7.5).iter().map(|q| [q[0], q[1] + half, 0.0]).collect());
        }
        contour(&mut lines, "AK", &to_pts(&outer));
        for lp in &inner {
            let rev = cc_detail::plate_shape::reverse_loop(&to_pts(lp));
            contour(&mut lines, "IK", &rev);
        }
    } else if is_plate {
        rect(&mut lines, &mut front, "v", 0.0, l, p.b());
    } else if k == "L" {
        rect(&mut lines, &mut front, "v", 0.0, l, p.b());
        rect(&mut lines, &mut front, "u", 0.0, l, p.h.unwrap_or(p.b()));
    } else if k == "CHS" {
        rect(&mut lines, &mut front, "v", 0.0, l, p.big_d());
    } else if k == "C" {
        // Y = d/2 - v: the web outline mirrored top for bottom (reversed to stay counter-clockwise)
        let w = flipped(&web_outline(l, p.d(), &copes, &sq0, &sq1), p.d());
        ak(&mut lines, &mut front, "v", &w);
        for (face, side) in [("o", "bottom"), ("u", "top")] {
            let (x0, x1) = flange_span(l, &copes, side, p.tf());
            rect(&mut lines, &mut front, face, x0, x1, p.bf());
        }
    } else {
        let h = if k == "RHS" { p.h.unwrap_or(f64::NAN) } else { p.d() };
        let tf = if k == "RHS" { p.t() } else { p.tf() };
        let w = if k == "RHS" { p.b() } else { p.bf() };
        if ec.is_some() {
            let s0 = |y: f64| part.end_x("start", 0.0, y - h / 2.0);
            let s1 = |y: f64| part.end_x("end", 0.0, y - h / 2.0);
            ak(&mut lines, &mut front, "v", &web_outline(l, h, &copes, &s0, &s1));
            // each flange's outside face: y = w/2 - u from the behind edge (the copes' notches are square, as before)
            for (face, side, v) in [("o", "top", h / 2.0), ("u", "bottom", -h / 2.0)] {
                let (x0, x1) = flange_span(l, &copes, side, tf);
                let (c0, c1) = (x0 > 0.0, x1 < l);
                let at = |end: &str, y: f64| part.end_x(end, w / 2.0 - y, v);
                ak(
                    &mut lines,
                    &mut front,
                    face,
                    &[
                        [if c0 { x0 } else { at("start", 0.0) }, 0.0, 0.0],
                        [if c1 { x1 } else { at("end", 0.0) }, 0.0, 0.0],
                        [if c1 { x1 } else { at("end", w) }, w, 0.0],
                        [if c0 { x0 } else { at("start", w) }, w, 0.0],
                    ],
                );
            }
        } else {
            ak(&mut lines, &mut front, "v", &web_outline(l, h, &copes, &sq0, &sq1));
            if k == "RHS" {
                ak(&mut lines, &mut front, "h", &web_outline(l, h, &copes, &sq0, &sq1));
            }
            for (face, side) in [("o", "top"), ("u", "bottom")] {
                let (x0, x1) = flange_span(l, &copes, side, tf);
                rect(&mut lines, &mut front, face, x0, x1, w);
            }
        }
    }

    // holes
    let at = |face: &str, x: f64, y: f64, d: f64, wall: f64| -> Vec<(&'static str, f64, f64, f64)> {
        if is_plate {
            return vec![("v", x, y + p.b() / 2.0, d)];
        }
        let hgt = p.h.unwrap_or(f64::NAN);
        match k {
            "C" => {
                if face == "web" {
                    vec![("v", x, p.d() / 2.0 - y, d)]
                } else {
                    vec![(if face == "top" { "u" } else { "o" }, x, y + p.bf() / 2.0, d)]
                }
            }
            "RHS" => {
                if face == "web" {
                    let faces: Vec<&'static str> =
                        if wall != 0.0 && !wall.is_nan() { vec![if wall < 0.0 { "v" } else { "h" }] } else { vec!["v", "h"] };
                    faces.into_iter().map(|f| (f, x, y + hgt / 2.0, d)).collect()
                } else {
                    vec![(if face == "top" { "o" } else { "u" }, x, p.b() / 2.0 - y, d)]
                }
            }
            "L" => vec![if face == "web" { ("u", x, y + p.h.unwrap_or(p.b()) / 2.0, d) } else { ("v", x, y + p.b() / 2.0, d) }],
            _ => {
                if face == "web" {
                    vec![("v", x, y + p.d() / 2.0, d)]
                } else {
                    vec![(if face == "top" { "o" } else { "u" }, x, p.bf() / 2.0 - y, d)]
                }
            }
        }
    };
    // a slot (flag l): from the center of its first round end, the run to the other one, and an angle that turns it counter-clockwise
    let mut holes: Vec<(&str, f64, f64, f64, Option<[f64; 3]>)> = Vec::new();
    for hh in &part.holes {
        match hh.slot {
            None => holes.extend(at(&hh.face, hh.x, hh.y, hh.d, hh.wall).into_iter().map(|(f, x, y, d)| (f, x, y, d, None))),
            Some(s) => {
                let sh = cc_detail::slot::SlotHole { x: hh.x, y: hh.y, d: hh.d, slot: Some(s), wall: hh.wall, sh: false };
                let [e1, e2] = cc_detail::slot::slot_ends(&sh);
                let p1 = at(&hh.face, e1[0], e1[1], hh.d, hh.wall);
                let p2 = at(&hh.face, e2[0], e2[1], hh.d, hh.wall);
                for (q, r) in p1.iter().zip(&p2) {
                    let (s0, e) = if q.2 < r.2 - 0.005 || ((q.2 - r.2).abs() <= 0.005 && q.1 <= r.1) { (q, r) } else { (r, q) };
                    let a = cc_detail::js::atan2(e.2 - s0.2, e.1 - s0.1) * 180.0 / std::f64::consts::PI;
                    let up = (a - 90.0).abs() < 0.01;
                    holes.push((
                        s0.0,
                        s0.1,
                        s0.2,
                        s0.3,
                        Some([if up { 0.0 } else { s.run }, if up { s.run } else { 0.0 }, if up || a.abs() < 0.01 { 0.0 } else { a }]),
                    ));
                }
            }
        }
    }
    if !holes.is_empty() {
        lines.push("BO".into());
        for (face, x, y, d, slot) in &holes {
            let mut row = format!("  {face}{}{}{}{}", pad(&f2(*x)), pad(&f2(*y)), pad(&f2(*d)), pad(&f2(0.0)));
            if let Some(s) = slot {
                row.push('l');
                for v in s {
                    row.push_str(&pad(&f2(*v)));
                }
            }
            lines.push(row);
        }
    }
    // bent plates (standard p. 18, block KA): one row a bend line, on the plate not yet bent: its two end points, the angle and the inside radius
    if is_plate && let Some(b) = &part.shaped.bends {
        lines.push("KA".into());
        for q in &b.layout.bends {
            lines.push(format!(
                "  {}{}{}{}{}{}",
                pad(&f2(q.at)),
                pad(&f2(0.0)),
                pad(&f2(q.at)),
                pad(&f2(p.b())),
                pad(&f2(q.angle)),
                pad(&f2(q.r))
            ));
        }
    }
    // markings: the outlines of the plates welded on, then the part mark
    for o in &info.outlines {
        lines.push("KO".into());
        for q in o.pts.iter().chain(o.pts.first()) {
            lines.push(format!("  {}{}{}{}", o.face, pad(&f2(q[0])), pad(&f2(q[1])), pad("0.00")));
        }
    }
    if info.sign && !base.mark.trim().is_empty() {
        let text = txt(&base.mark);
        let w = text.encode_utf16().count() as f64 * 0.7 * SIGN_H;
        let mut busy: Vec<[f64; 4]> =
            holes.iter().filter(|q| q.0 == "v").map(|q| [q.1 - q.3 / 2.0, q.2 - q.3 / 2.0, q.1 + q.3 / 2.0, q.2 + q.3 / 2.0]).collect();
        busy.extend(info.outlines.iter().chain(&info.under).filter(|o| o.face == 'v').map(|o| box_of(&o.pts)));
        if let Some(at) = sign_place(&part, w, &front, &busy) {
            lines.push("SI".into());
            lines.push(format!("  v{}{}{} {}r {text}", pad(&f2(at[0])), pad(&f2(at[1])), pad("0.00"), num_to_string(SIGN_H)));
        }
    }
    lines.push("EN".into());
    format!("{}\r\n", lines.join("\r\n"))
}

/// The smallest convex loop round some points, counter-clockwise.
fn hull(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut s: Vec<[f64; 2]> = pts.to_vec();
    s.sort_by(|a, b| cc_detail::js::ord(a[0] - b[0]).then_with(|| cc_detail::js::ord(a[1] - b[1])));
    let turn = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |list: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut h: Vec<[f64; 2]> = Vec::new();
        for q in list {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], *q) <= 1e-3 {
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let mut out = half(&s);
    s.reverse();
    out.extend(half(&s));
    out
}
/// The plates each part is welded to, from build()'s welds.
fn mates_of(built: &Built, id: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in &built.welds {
        if w.between.iter().any(|x| x == id) {
            for b in &w.between {
                if b != id && !out.contains(b) {
                    out.push(b.clone());
                }
            }
        }
    }
    out
}
/// Where the plates welded to an I-shape sit on its faces, for the NC file's KO blocks: each a closed loop, counter-clockwise, in the file's x, y (the
/// same as its holes'). A plate that stands on the face gives its footprint, one that lies on it its outline, cut off at the face's edges. Only a plate
/// with a weld to the part that touches its web (front v at -u, behind h) or a flange's outside.
pub fn nc_outlines(part: &Part, built: &Built) -> Vec<Outline> {
    if part.profile.kind != "I" {
        return vec![];
    }
    let p = &part.profile;
    let (d2, w2, tol) = (p.d() / 2.0, p.tw() / 2.0, 1.0);
    let mut out: Vec<Outline> = Vec::new();
    for id in mates_of(built, &part.id) {
        let Some(q) = built.get(&id) else { continue };
        if q.profile.kind != "PL" {
            continue;
        }
        let loc: Vec<[f64; 3]> = cc_detail::plate_shape::world_corners(&part_value(q))
            .iter()
            .map(|c| {
                let l = to_local(&part.frame, *c, part.voff);
                [l.x, l.u, l.v]
            })
            .collect();
        for (face, i, at) in [('v', 1usize, -w2), ('h', 1, w2), ('o', 2, d2), ('u', 2, -d2)] {
            let on = |c: &[f64; 3]| (c[i] - at).abs() < tol;
            let touch: Vec<[f64; 3]> = loc.iter().filter(|c| on(c)).copied().collect();
            if touch.len() < 3 {
                continue;
            }
            let half = loc.len() / 2;
            let flat = touch.len() == half && [&loc[..half], &loc[half..]].iter().any(|l| l.iter().all(on));
            let mut pts: Vec<[f64; 2]> =
                touch.iter().map(|c| if i == 1 { [c[0], c[2] + d2] } else { [c[0], p.bf() / 2.0 - c[1]] }).collect();
            if !flat {
                pts = hull(&pts);
            } else {
                let area = cc_detail::plate_shape::loop_area(&pts.iter().map(|q| [q[0], q[1], 0.0]).collect::<Vec<_>>());
                if area < 0.0 {
                    pts.reverse();
                }
            }
            let clipped = clip_to(&pts, [0.0, 0.0, part.length, if i == 1 { p.d() } else { p.bf() }]);
            let n = clipped.len();
            let pts: Vec<[f64; 2]> = clipped
                .iter()
                .enumerate()
                .filter(|(k, c)| hypot(c[0] - clipped[(k + 1) % n][0], c[1] - clipped[(k + 1) % n][1]) > 0.005)
                .map(|(_, c)| *c)
                .collect();
            if pts.len() < 3 {
                continue;
            }
            let [x0, y0, x1, y1] = box_of(&pts);
            if x1 - x0 < 0.5 || y1 - y0 < 0.5 {
                continue;
            }
            let mut first = 0;
            for (n, c) in pts.iter().enumerate() {
                let b = pts[first];
                if c[0] < b[0] - 0.005 || (c[0] < b[0] + 0.005 && c[1] < b[1]) {
                    first = n;
                }
            }
            let mut rot: Vec<[f64; 2]> = pts[first..].to_vec();
            rot.extend_from_slice(&pts[..first]);
            out.push(Outline { face, pts: rot });
        }
    }
    out.sort_by(|a, b| {
        a.face
            .cmp(&b.face)
            .then_with(|| cc_detail::js::ord(a.pts[0][0] - b.pts[0][0]))
            .then_with(|| cc_detail::js::ord(a.pts[0][1] - b.pts[0][1]))
    });
    out
}
/// The outlines of an I-shape's piece turned over by variant v (marks.js): the same places, in the coordinates of the piece it is laid on.
fn turn_outlines(list: &[Outline], part: &Part, v: &str) -> Vec<Outline> {
    let p = &part.profile;
    let (rev, fu, fv) = (v == "rv" || v == "ru", v == "rv" || v == "rx", v == "ru" || v == "rx");
    list.iter()
        .map(|o| {
            let web = o.face == 'v' || o.face == 'h';
            let (other, over, hh) = (if web { fu } else { fv }, if web { fv } else { fu }, if web { p.d() } else { p.bf() });
            let face = if other {
                match o.face {
                    'v' => 'h',
                    'h' => 'v',
                    'o' => 'u',
                    _ => 'o',
                }
            } else {
                o.face
            };
            Outline {
                face,
                pts: o.pts.iter().map(|&[x, y]| [if rev { part.length - x } else { x }, if over { hh - y } else { y }]).collect(),
            }
        })
        .collect()
}
/// Do two lists of outlines mark the same places, within the marks' 1 mm?
fn same_outlines(a: &[Outline], b: &[Outline]) -> bool {
    let near =
        |l: &[[f64; 2]], m: &[[f64; 2]]| l.iter().all(|q| m.iter().any(|c| (c[0] - q[0]).abs() <= 1.01 && (c[1] - q[1]).abs() <= 1.01));
    let mut left: Vec<&Outline> = b.iter().collect();
    a.len() == b.len()
        && a.iter().all(|o| match left.iter().position(|q| q.face == o.face && near(&q.pts, &o.pts) && near(&o.pts, &q.pts)) {
            Some(i) => {
                left.remove(i);
                true
            }
            None => false,
        })
}
/// What [`mark_outlines`] says.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkOutlines {
    pub outlines: Vec<Outline>,
    pub under: Vec<Outline>,
    pub differ: bool,
}
/// The outlines for the one file of a part mark. ids: the pieces with the mark; the file is the first one's. Pieces alike as parts can have their plates at
/// different places: then no outline is right for all of them, `outlines` is empty, `differ` is true and `under` has every place where one of them has a plate.
pub fn mark_outlines(ids: &[String], built: &Built) -> Option<MarkOutlines> {
    let first = built.get(ids.first()?)?;
    let outlines = nc_outlines(first, built);
    let mut under = outlines.clone();
    let mut differ = false;
    for id in ids.iter().skip(1) {
        let q = built.get(id)?;
        let o = nc_outlines(q, built);
        if o.is_empty() && outlines.is_empty() {
            continue;
        }
        let seen: Vec<Vec<Outline>> = cc_detail::marks::turns_onto(q, first, 1.0).iter().map(|v| turn_outlines(&o, q, v)).collect();
        if seen.iter().any(|s| same_outlines(s, &outlines)) {
            continue;
        }
        differ = true;
        under.extend(seen.first().cloned().unwrap_or_else(|| o.clone()));
    }
    Some(if differ { MarkOutlines { outlines: vec![], under, differ } } else { MarkOutlines { outlines, under: vec![], differ } })
}
