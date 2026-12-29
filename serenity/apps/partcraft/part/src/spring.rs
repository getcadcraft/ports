//! spring.js (0.17.0) and spring-mesh.js: the Printed hardware kind "spring" (DOM-free). Flat springs a 3D printer suits, laid on their plane and
//! pushed `thick` up. Lengths in millimetres, 64-bit. Outlines, checks, a rough stiffness, the print warnings, and the solid on the Manifold kernel.
//! The material table is materials.js's moduli (the names come from the catalog: `study.mat.<id>`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use cc_manifold::{CrossSection, FillRule, Manifold, OpType};
use serde_json::{Value, json};

pub const SPRING_KINDS: [&str; 1] = ["spring"];
pub const SPRING_FORMS: [&str; 4] = ["spiral", "serpentine", "leaf", "centering"];
pub const SPRING_FIELDS: [&str; 23] = [
    "spStrip", "thick", "spTurns", "spGap", "spBends", "spPitch", "spSpan", "spEnd", "spLength", "spCamber", "spEye", "spArms", "spOuter",
    "spRing", "spCurve", "spHub", "spBore", "spTab", "spTabW", "spHole", "wall", "nozzle", "spMinGap",
];
pub const SPRING_MAX_TURNS: f64 = 40.0;
pub const SPRING_MAX_BENDS: f64 = 60.0;
pub const SPRING_MAX_ARMS: f64 = 12.0;
pub const SPRING_MAX_SIZE: f64 = 2000.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;
type P2 = [f64; 2];

/// `MATERIALS`: id and Young's modulus (MPa).
pub const MATERIAL_MODULI: [(&str, f64); 7] = [
    ("steel", 200_000.0),
    ("ss304", 193_000.0),
    ("al6061", 68_900.0),
    ("ti64", 113_800.0),
    ("abs", 2_300.0),
    ("pla", 3_600.0),
    ("nylon", 2_900.0),
];

/// `SPRING_DEFAULTS`.
pub fn spring_defaults() -> Value {
    json!({"op": "new", "spForm": "spiral", "spStrip": 1.2, "thick": 3, "spTurns": 4, "spGap": 1.5, "spHub": 12, "spBore": 5, "spTab": 8, "spTabW": 9, "spHole": 3.4,
        "spBends": 4, "spPitch": 4, "spSpan": 20, "spEnd": 8, "spLength": 60, "spCamber": 8, "spEye": 10, "spArms": 3, "spOuter": 60, "spRing": 3, "spCurve": 4,
        "wall": 1.2, "nozzle": 0.4, "spMinGap": 0.4})
}
fn forms_of(k: &str) -> Option<&'static [&'static str]> {
    Some(match k {
        "spTurns" | "spGap" | "spTab" | "spTabW" => &["spiral"],
        "spBends" | "spPitch" | "spSpan" | "spEnd" => &["serpentine"],
        "spLength" | "spCamber" | "spEye" => &["leaf"],
        "spArms" | "spOuter" | "spRing" | "spCurve" => &["centering"],
        "spHub" | "spBore" => &["spiral", "centering"],
        "spHole" => &["spiral", "serpentine", "leaf"],
        _ => return None,
    })
}
/// `springShows(f, k)`.
pub fn spring_shows(f: &Value, k: &str) -> bool {
    forms_of(k).is_none_or(|l| l.contains(&jv::s(f, "spForm")))
}

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn hyp(a: f64, b: f64) -> f64 {
    js::hypot2(a, b)
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// `stripOutline(pts, w)`: a strip `w` wide along the polyline `pts` (mitred joints) → its outline, counter-clockwise. (The JS throws for fewer than
/// two points; an empty outline comes back here.)
pub fn strip_outline(pts: &[P2], w: f64) -> Vec<P2> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let h = w / 2.0;
    let (mut left, mut right): (Vec<P2>, Vec<P2>) = (Vec::new(), Vec::new());
    let unit = |a: P2, b: P2| {
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let m = hyp(x, y);
        [x / m, y / m]
    };
    let last = pts.len() - 1;
    for i in 0..pts.len() {
        let d0 = unit(pts[i.saturating_sub(1)], pts[js::max(1.0, i as f64) as usize]);
        let d1 = unit(pts[i.min(pts.len() - 2)], pts[(i + 1).min(last)]);
        let (mut tx, mut ty) = (d0[0] + d1[0], d0[1] + d1[1]);
        let m = hyp(tx, ty);
        tx /= m;
        ty /= m;
        let k = h / js::max(0.5, tx * d0[0] + ty * d0[1]);
        left.push([pts[i][0] - ty * k, pts[i][1] + tx * k]);
        right.push([pts[i][0] + ty * k, pts[i][1] - tx * k]);
    }
    left.reverse();
    right.extend(left);
    right
}

/// `spiralPitch(f)`.
pub fn spiral_pitch(f: &Value) -> f64 {
    n(f, "spStrip") + n(f, "spGap")
}
/// `spiralStart(f)`.
pub fn spiral_start(f: &Value) -> f64 {
    n(f, "spHub") / 2.0 + n(f, "spGap") + n(f, "spStrip") / 2.0
}
/// `spiralLine(f, per = 96)`.
pub fn spiral_line(f: &Value, per: f64) -> Vec<P2> {
    let turns = n(f, "spTurns");
    let cnt = js::max(8.0, (per * turns).ceil());
    let (r0, p) = (spiral_start(f), spiral_pitch(f));
    let mut out = Vec::new();
    let mut i = 0.0;
    while i <= cnt && out.len() < 50_000_000 {
        let a = TAU * turns * i / cnt;
        let r = r0 + p * turns * i / cnt;
        out.push([r * js::cos(a), r * js::sin(a)]);
        i += 1.0;
    }
    out
}
/// `serpentineLength(f)`: the free length of the zig-zag between the two blocks.
pub fn serpentine_length(f: &Value) -> f64 {
    2.0 * (n(f, "spPitch") - n(f, "spStrip") / 2.0) + n(f, "spBends") * n(f, "spPitch")
}
/// `serpentineLine(f)`.
pub fn serpentine_line(f: &Value) -> Vec<P2> {
    let (pitch, strip, bends) = (n(f, "spPitch"), n(f, "spStrip"), n(f, "spBends"));
    let rr = pitch / 2.0;
    let a = n(f, "spSpan") / 2.0 - strip / 2.0 - rr;
    let x0 = pitch - strip / 2.0;
    let l = serpentine_length(f);
    let mut pts: Vec<P2> = vec![[0.0, 0.0]];
    let mut arc = |pts: &mut Vec<P2>, cx: f64, cy: f64, a0: f64, a1: f64, cnt: i32| {
        for i in 0..=cnt {
            let t = a0 + (a1 - a0) * f64::from(i) / f64::from(cnt);
            let p = [cx + rr * js::cos(t), cy + rr * js::sin(t)];
            let q = pts[pts.len() - 1];
            if hyp(p[0] - q[0], p[1] - q[1]) > 1e-7 {
                pts.push(p);
            }
        }
    };
    arc(&mut pts, x0 - rr, rr, -std::f64::consts::PI / 2.0, 0.0, 12);
    let mut k = 0.0;
    while k < bends && k < 100_000.0 {
        let s = if k % 2.0 == 0.0 { 1.0 } else { -1.0 };
        arc(&mut pts, x0 + k * pitch + rr, s * a, std::f64::consts::PI, if s > 0.0 { 0.0 } else { TAU }, 24);
        k += 1.0;
    }
    let s = if (bends - 1.0) % 2.0 == 0.0 { 1.0 } else { -1.0 };
    let xn = x0 + bends * pitch;
    arc(&mut pts, xn + rr, s * rr, std::f64::consts::PI, if s > 0.0 { 1.5 * std::f64::consts::PI } else { std::f64::consts::PI / 2.0 }, 12);
    let q = pts[pts.len() - 1];
    if hyp(l - q[0], 0.0 - q[1]) > 1e-7 {
        pts.push([l, 0.0]);
    }
    pts.into_iter().map(|[x, y]| [x - l / 2.0, y]).collect()
}
/// `leafLine(f, n = 128)`.
pub fn leaf_line(f: &Value, cnt: usize) -> Vec<P2> {
    let (half, h) = (n(f, "spLength") / 2.0, n(f, "spCamber"));
    let mut out = Vec::new();
    if !(h > 1e-9) {
        for i in 0..=cnt {
            out.push([-half + n(f, "spLength") * i as f64 / cnt as f64, 0.0]);
        }
        return out;
    }
    let rr = (half * half + h * h) / (2.0 * h);
    let a = js::atan2(half, rr - h);
    for i in 0..=cnt {
        let u = -a + 2.0 * a * i as f64 / cnt as f64;
        out.push([rr * js::sin(u), h - rr + rr * js::cos(u) - h / 2.0]);
    }
    out[0] = [-half, -h / 2.0];
    out[cnt] = [half, -h / 2.0];
    out
}
/// `armLine(f, n = 160)`: one centering arm from the hub's edge to the ring's inner edge, along +x.
pub fn arm_line(f: &Value, cnt: usize) -> Vec<P2> {
    let ra = n(f, "spHub") / 2.0;
    let rb = n(f, "spOuter") / 2.0 - n(f, "spRing");
    (0..=cnt)
        .map(|i| {
            let u = i as f64 / cnt as f64;
            [ra + (rb - ra) * u, if i == cnt { 0.0 } else { n(f, "spCurve") * js::sin(TAU * u) }]
        })
        .collect()
}
fn turned(pts: &[P2], a: f64) -> Vec<P2> {
    pts.iter().map(|[x, y]| [x * js::cos(a) - y * js::sin(a), x * js::sin(a) + y * js::cos(a)]).collect()
}
/// The arm with a short straight run at each end, so it is well joined to the hub and the ring.
fn arm_joined(f: &Value) -> Vec<P2> {
    let line = arm_line(f, 160);
    let over = |p: P2, q: P2, d: f64| {
        let m = hyp(q[0] - p[0], q[1] - p[1]);
        [q[0] + (q[0] - p[0]) / m * d, q[1] + (q[1] - p[1]) / m * d]
    };
    let inner = js::min(n(f, "spStrip"), (n(f, "spHub") - n(f, "spBore")) / 4.0);
    let outer = js::min(n(f, "spStrip"), n(f, "spRing") / 2.0);
    let l = line.len();
    let mut out = vec![over(line[1], line[0], inner)];
    out.extend(&line);
    out.push(over(line[l - 2], line[l - 1], outer));
    out
}
/// `armClearances(f)`: the smallest free gap between neighbouring arms, and between an arm's swing and the ring.
pub fn arm_clearances(f: &Value) -> (f64, f64) {
    let line = arm_line(f, 240);
    let ra = n(f, "spHub") / 2.0;
    let rb = n(f, "spOuter") / 2.0 - n(f, "spRing");
    let w = n(f, "spStrip");
    let mid: Vec<P2> = line
        .iter()
        .copied()
        .filter(|[x, y]| {
            let r = hyp(*x, *y);
            r > ra + w && r < rb - w
        })
        .collect();
    let next = turned(&mid, TAU / n(f, "spArms"));
    let mut arms = f64::INFINITY;
    for p in &mid {
        for q in &next {
            arms = js::min(arms, hyp(p[0] - q[0], p[1] - q[1]) - w);
        }
    }
    let mut ring = f64::INFINITY;
    for p in &line[24..=204] {
        ring = js::min(ring, rb - hyp(p[0], p[1]) - w / 2.0);
    }
    (arms, ring)
}
/// `springGap(f)`: the smallest free gap the strip leaves (mm), or none where there is none to speak of (a leaf).
pub fn spring_gap(f: &Value) -> Option<f64> {
    match jv::s(f, "spForm") {
        "spiral" => Some(n(f, "spGap")),
        "serpentine" => Some(n(f, "spPitch") - n(f, "spStrip")),
        "centering" => {
            let (a, r) = arm_clearances(f);
            let g = js::min(a, r);
            if g.is_finite() { Some(g) } else { None }
        }
        _ => None,
    }
}

fn pair(k: &str, v: Option<Value>) -> Option<Value> {
    Some(v.map_or_else(|| json!([k]), |v| json!([k, v])))
}
/// `springProblem(f)`: `[message key, values?]` when the sizes cannot make the spring, else none.
pub fn spring_problem(f: &Value) -> Option<Value> {
    let pos = |v: f64| v.is_finite() && v > 0.0 && v <= SPRING_MAX_SIZE;
    let nn = |v: f64| v.is_finite() && (0.0..=SPRING_MAX_SIZE).contains(&v);
    let form = jv::s(f, "spForm");
    if !SPRING_FORMS.contains(&form) {
        return pair("hardware.err.kind", None);
    }
    let op = jv::s(f, "op");
    if op != "add" && op != "new" {
        return pair("hardware.err.spring_op", None);
    }
    let (strip, wall, hole_d) = (n(f, "spStrip"), n(f, "wall"), n(f, "spHole"));
    if !(pos(strip) && pos(n(f, "thick")) && pos(wall) && pos(n(f, "nozzle")) && nn(n(f, "spMinGap")) && nn(hole_d)) {
        return pair("hardware.err.positive", None);
    }
    let w = strip;
    let hole = |room: f64| -> Option<Value> {
        if hole_d > 0.0 && hole_d + 2.0 * wall > room + 1e-9 {
            pair("hardware.err.spring_hole", Some(json!({"max": nv(r6(js::max(0.0, room - 2.0 * wall)))})))
        } else {
            None
        }
    };
    let (sp_hub, sp_bore) = (n(f, "spHub"), n(f, "spBore"));
    let hub = || -> Option<Value> {
        if !(pos(sp_hub) && nn(sp_bore)) {
            pair("hardware.err.positive", None)
        } else if sp_hub < sp_bore + 2.0 * wall - 1e-9 {
            pair("hardware.err.spring_hub", Some(json!({"min": nv(r6(sp_bore + 2.0 * wall))})))
        } else {
            None
        }
    };
    if form == "spiral" {
        let gap = n(f, "spGap");
        if !(gap.is_finite() && pos(n(f, "spTab")) && pos(n(f, "spTabW"))) {
            return pair("hardware.err.positive", None);
        }
        if !(gap >= 0.05 && gap <= SPRING_MAX_SIZE) {
            return pair("hardware.err.spring_cross", Some(json!({"min": 0.05})));
        }
        let turns = n(f, "spTurns");
        if !(turns >= 1.0 && turns <= SPRING_MAX_TURNS) {
            return pair("hardware.err.spring_turns", Some(json!({"max": SPRING_MAX_TURNS})));
        }
        return hub()
            .or_else(|| if sp_hub / 2.0 < w { pair("hardware.err.spring_hub", Some(json!({"min": nv(r6(2.0 * w))}))) } else { None })
            .or_else(|| hole(js::min(n(f, "spTab"), n(f, "spTabW"))));
    }
    if form == "serpentine" {
        let (pitch, span) = (n(f, "spPitch"), n(f, "spSpan"));
        if !(pos(pitch) && pos(span) && pos(n(f, "spEnd"))) {
            return pair("hardware.err.positive", None);
        }
        let bends = n(f, "spBends");
        if !(js::is_integer(bends) && bends >= 1.0 && bends <= SPRING_MAX_BENDS) {
            return pair("hardware.err.spring_bends", Some(json!({"max": SPRING_MAX_BENDS})));
        }
        if pitch - w < 0.05 - 1e-9 {
            return pair("hardware.err.spring_pitch", Some(json!({"min": nv(r6(w + 0.05))})));
        }
        if span < w + 2.0 * pitch - 1e-9 {
            return pair("hardware.err.spring_span", Some(json!({"min": nv(r6(w + 2.0 * pitch))})));
        }
        return hole(js::min(n(f, "spEnd"), span));
    }
    if form == "leaf" {
        let (len, eye) = (n(f, "spLength"), n(f, "spEye"));
        if !(pos(len) && nn(n(f, "spCamber")) && pos(eye)) {
            return pair("hardware.err.positive", None);
        }
        if eye < w - 1e-9 {
            return pair("hardware.err.spring_eye", Some(json!({"min": nv(r6(w))})));
        }
        if len < eye + w - 1e-9 {
            return pair("hardware.err.spring_short", Some(json!({"min": nv(r6(eye + w))})));
        }
        if n(f, "spCamber") > len / 2.0 + 1e-9 {
            return pair("hardware.err.spring_camber", Some(json!({"max": nv(r6(len / 2.0))})));
        }
        return hole(eye);
    }
    if !(pos(n(f, "spOuter")) && pos(n(f, "spRing")) && nn(n(f, "spCurve"))) {
        return pair("hardware.err.positive", None);
    }
    let arms = n(f, "spArms");
    if !(js::is_integer(arms) && arms >= 2.0 && arms <= SPRING_MAX_ARMS) {
        return pair("hardware.err.spring_arms", Some(json!({"max": SPRING_MAX_ARMS})));
    }
    if let Some(h) = hub() {
        return Some(h);
    }
    let free = n(f, "spOuter") / 2.0 - n(f, "spRing") - sp_hub / 2.0;
    if !(free >= 2.0 * w) {
        return pair("hardware.err.spring_ring", Some(json!({"min": nv(r6(sp_hub + 2.0 * n(f, "spRing") + 4.0 * w))})));
    }
    let most = free * free / (4.0 * std::f64::consts::PI * std::f64::consts::PI * w);
    if n(f, "spCurve") > most + 1e-9 {
        return pair("hardware.err.spring_curve", Some(json!({"max": nv(r6(most))})));
    }
    let (a, r) = arm_clearances(f);
    if r < 0.05 || a < 0.05 {
        return pair("hardware.err.spring_meet", None);
    }
    None
}

/// A piece of the spring's outline: a disc, a ring, or a closed polygon.
#[derive(Clone, Debug)]
pub enum Piece {
    Disc { x: f64, y: f64, r: f64 },
    Ring { outer: f64, inner: f64 },
    Poly(Vec<P2>),
}
/// A hole to cut: a disc.
#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}
/// `springShape(f)`'s answer: the outlines to join, the holes to cut after, the radius to keep inside.
#[derive(Clone, Debug)]
pub struct Shape {
    pub add: Vec<Piece>,
    pub holes: Vec<Hole>,
    pub clip: Option<f64>,
}
impl Shape {
    pub fn to_json(&self) -> Value {
        let pts = |p: &[P2]| Value::Array(p.iter().map(|q| json!([nv(q[0]), nv(q[1])])).collect());
        let add: Vec<Value> = self
            .add
            .iter()
            .map(|a| match a {
                Piece::Disc { x, y, r } => json!({"x": nv(*x), "y": nv(*y), "r": nv(*r)}),
                Piece::Ring { outer, inner } => json!({"ring": true, "outer": nv(*outer), "inner": nv(*inner)}),
                Piece::Poly(p) => pts(p),
            })
            .collect();
        let holes: Vec<Value> = self.holes.iter().map(|h| json!({"x": nv(h.x), "y": nv(h.y), "r": nv(h.r)})).collect();
        json!({"add": add, "holes": holes, "clip": self.clip.map_or(Value::Null, nv)})
    }
}
/// `springShape(f)`: the outline on the spring's plane.
pub fn spring_shape(f: &Value) -> Shape {
    let w = n(f, "spStrip");
    let (mut add, mut holes): (Vec<Piece>, Vec<Hole>) = (Vec::new(), Vec::new());
    let hole_d = n(f, "spHole");
    let mut hole = |holes: &mut Vec<Hole>, x: f64, y: f64| {
        if hole_d > 0.0 {
            holes.push(Hole { x, y, r: hole_d / 2.0 });
        }
    };
    let form = jv::s(f, "spForm");
    if form == "spiral" {
        let turns = n(f, "spTurns");
        let line = spiral_line(f, 96.0);
        let rr = n(f, "spHub") / 2.0;
        let r0 = spiral_start(f);
        let re = r0 + spiral_pitch(f) * turns;
        let ae = TAU * turns;
        add.push(Piece::Disc { x: 0.0, y: 0.0, r: rr });
        add.push(Piece::Poly(rect(js::max(0.0, rr - js::min(2.0, rr / 2.0)), 0.0, r0 + w / 2.0, w)));
        add.push(Piece::Poly(strip_outline(&line, w)));
        let span = js::min(n(f, "spTabW") / re, TAU * js::min(turns, 1.0) / 3.0);
        let out = re + w / 2.0 + n(f, "spTab");
        let p = spiral_pitch(f);
        let cnt = 24;
        let mut tab: Vec<P2> = Vec::new();
        for i in 0..=cnt {
            let a = ae - span + span * f64::from(i) / f64::from(cnt);
            let r = re - p * (ae - a) / TAU;
            tab.push([r * js::cos(a), r * js::sin(a)]);
        }
        for i in (0..=cnt).rev() {
            let a = ae - span + span * f64::from(i) / f64::from(cnt);
            tab.push([out * js::cos(a), out * js::sin(a)]);
        }
        tab.reverse();
        add.push(Piece::Poly(tab));
        let rh = re + w / 2.0 + n(f, "spTab") / 2.0;
        let ah = ae - span / 2.0;
        hole(&mut holes, rh * js::cos(ah), rh * js::sin(ah));
        if n(f, "spBore") > 0.0 {
            holes.push(Hole { x: 0.0, y: 0.0, r: n(f, "spBore") / 2.0 });
        }
        return Shape { add, holes, clip: None };
    }
    if form == "serpentine" {
        let line = serpentine_line(f);
        let l = serpentine_length(f);
        let over = js::min(n(f, "spEnd") / 2.0, w);
        let mut pts: Vec<P2> = vec![[-l / 2.0 - over, 0.0]];
        if line.len() >= 2 {
            pts.extend(&line[1..line.len() - 1]);
        }
        pts.push([l / 2.0 + over, 0.0]);
        add.push(Piece::Poly(strip_outline(&pts, w)));
        for s in [-1.0, 1.0] {
            let (a, b) = (s * l / 2.0, s * (l / 2.0 + n(f, "spEnd")));
            add.push(Piece::Poly(rect(js::min(a, b), -n(f, "spSpan") / 2.0, js::max(a, b), n(f, "spSpan") / 2.0)));
            hole(&mut holes, s * (l / 2.0 + n(f, "spEnd") / 2.0), 0.0);
        }
        return Shape { add, holes, clip: None };
    }
    if form == "leaf" {
        let line = leaf_line(f, 128);
        add.push(Piece::Poly(strip_outline(&line, w)));
        for [x, y] in [line[0], line[line.len() - 1]] {
            add.push(Piece::Disc { x, y, r: n(f, "spEye") / 2.0 });
            hole(&mut holes, x, y);
        }
        return Shape { add, holes, clip: None };
    }
    let o = n(f, "spOuter") / 2.0;
    let ri = o - n(f, "spRing");
    let arm = strip_outline(&arm_joined(f), w);
    add.push(Piece::Ring { outer: o, inner: ri });
    add.push(Piece::Disc { x: 0.0, y: 0.0, r: n(f, "spHub") / 2.0 });
    let arms = n(f, "spArms");
    let mut k = 0.0;
    while k < arms && k < 1000.0 {
        add.push(Piece::Poly(turned(&arm, TAU * k / arms)));
        k += 1.0;
    }
    if n(f, "spBore") > 0.0 {
        holes.push(Hole { x: 0.0, y: 0.0, r: n(f, "spBore") / 2.0 });
    }
    Shape { add, holes, clip: Some(o) }
}

/// `lineLength(pts)`.
pub fn line_length(pts: &[P2]) -> f64 {
    pts.windows(2).fold(0.0, |s, w| s + hyp(w[1][0] - w[0][0], w[1][1] - w[0][1]))
}
/// `along(pts, fn)`: fn at each segment's middle: fn(x, y, ds, tx, ty).
fn along(pts: &[P2], mut f: impl FnMut(f64, f64, f64, f64, f64)) {
    for w in pts.windows(2) {
        let ([ax, ay], [bx, by]) = (w[0], w[1]);
        let ds = hyp(bx - ax, by - ay);
        if ds > 0.0 {
            f((ax + bx) / 2.0, (ay + by) / 2.0, ds, (bx - ax) / ds, (by - ay) / ds);
        }
    }
}
/// `springModulus(part)`'s answer.
#[derive(Clone, Debug)]
pub struct Modulus {
    pub e: f64,
    pub name: Value,
    pub assumed: bool,
    pub other: Option<Value>,
}
impl Modulus {
    pub fn to_json(&self) -> Value {
        let mut o = json!({"E": nv(self.e), "name": self.name, "assumed": self.assumed});
        if let Some(x) = &self.other {
            jv::set(&mut o, "other", x.clone());
        }
        o
    }
}
/// `springModulus(part)` with the material names given by `name_of(id)` (the catalog's `study.mat.<id>`).
pub fn spring_modulus_with(part: &Value, name_of: &dyn Fn(&str) -> String) -> Modulus {
    let m = part.get("material").filter(|v| !v.is_null());
    let kept = part.get("printChoice").and_then(|p| p.get("material")).filter(|v| !v.is_null());
    if let Some(e) = m.and_then(|m| m.get("card")).and_then(|c| c.get("E")).and_then(Value::as_f64).filter(|e| *e > 0.0) {
        return Modulus { e, name: m.and_then(|m| m.get("name")).cloned().unwrap_or(Value::Null), assumed: false, other: None };
    }
    let by_name = |v: Option<&Value>| -> Option<(f64, String)> {
        let k = if jv::truthy(v) { js::string_of(v) } else { String::new() }.trim().to_lowercase();
        MATERIAL_MODULI.iter().find(|(id, _)| *id == k || name_of(id).to_lowercase() == k).map(|(id, e)| (*e, name_of(id)))
    };
    let found = by_name(m.and_then(|m| m.get("name"))).or_else(|| by_name(kept.and_then(|k| k.get("kind"))));
    if let Some((e, name)) = found {
        return Modulus { e, name: json!(name), assumed: false, other: None };
    }
    let other = {
        let a = m.and_then(|m| m.get("name"));
        if jv::truthy(a) {
            a.cloned().unwrap_or(Value::Null)
        } else {
            let b = kept.and_then(|k| k.get("name"));
            if jv::truthy(b) { b.cloned().unwrap_or(Value::Null) } else { json!("") }
        }
    };
    Modulus { e: 3600.0, name: json!(name_of("pla")), assumed: true, other: Some(other) }
}
/// `springModulus(part)`.
pub fn spring_modulus(part: &Value) -> Modulus {
    spring_modulus_with(part, &|id| t(&format!("study.mat.{id}"), &[]))
}

/// `springStiffness(f, E)`: a rough stiffness: spiral `{ torque, length }` (N·mm per degree), the others `{ rate, length }` (N per mm). E in MPa.
pub fn spring_stiffness(f: &Value, e: f64) -> Value {
    let (thick, strip) = (n(f, "thick"), n(f, "spStrip"));
    let ei = e * thick * js::pow(strip, 3.0) / 12.0;
    let ea = e * thick * strip;
    let form = jv::s(f, "spForm");
    if form == "spiral" {
        let length = line_length(&spiral_line(f, 360.0));
        return json!({"torque": nv(ei / length * std::f64::consts::PI / 180.0), "length": nv(length)});
    }
    if form == "leaf" {
        let line = leaf_line(f, 1024);
        let mut c = 0.0;
        along(&line, |x, _y, ds, _, _| {
            let m = (n(f, "spLength") / 2.0 - js::abs(x)) / 2.0;
            c += m * m * ds / ei;
        });
        return json!({"rate": nv(1.0 / c), "length": nv(line_length(&line))});
    }
    if form == "serpentine" {
        let line = serpentine_line(f);
        let (mut nn, mut sx, mut sxx, mut sy, mut sxy, mut syy, mut ax) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        along(&line, |x, y, ds, tx, _| {
            nn += ds;
            sx += x * ds;
            sxx += x * x * ds;
            sy += y * ds;
            sxy += x * y * ds;
            syy += y * y * ds;
            ax += tx * tx * ds;
        });
        let det = nn * sxx - sx * sx;
        let a = (sy * sxx - sx * sxy) / det;
        let b = (nn * sxy - sx * sy) / det;
        let c = (syy - a * sy - b * sxy) / ei + ax / ea;
        return json!({"rate": nv(1.0 / c), "length": nv(nn)});
    }
    let line = arm_line(f, 480);
    let (mut nn, mut sx, mut sy) = (0.0, 0.0, 0.0);
    along(&line, |x, y, ds, _, _| {
        nn += ds;
        sx += x * ds;
        sy += y * ds;
    });
    let (mx, my) = (sx / nn, sy / nn);
    let (mut cxx, mut cxy, mut cyy) = (0.0, 0.0, 0.0);
    along(&line, |x, y, ds, tx, ty| {
        let a = y - my;
        let b = -(x - mx);
        cxx += a * a * ds / ei + tx * tx * ds / ea;
        cxy += a * b * ds / ei + tx * ty * ds / ea;
        cyy += b * b * ds / ei + ty * ty * ds / ea;
    });
    let det = cxx * cyy - cxy * cxy;
    json!({"rate": nv(n(f, "spArms") / 2.0 * (cxx + cyy) / det), "length": nv(nn)})
}

/// `springWarnings(f)`: the print warnings as `(message key, values)`, the values already text.
pub fn spring_warning_parts(f: &Value) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    let mut out = Vec::new();
    let need = 2.0 * n(f, "nozzle");
    let gap = spring_gap(f);
    if n(f, "spStrip") < need - 1e-9 {
        out.push(("hardware.warn.spring_strip", vec![("have", js::num_str(r6(n(f, "spStrip")))), ("min", js::num_str(r6(need)))]));
    }
    if let Some(g) = gap {
        if g < n(f, "spMinGap") - 1e-9 {
            out.push((
                "hardware.warn.spring_gap",
                vec![("have", js::num_str(js::fixed_num(g, 3))), ("min", js::num_str(r6(n(f, "spMinGap"))))],
            ));
        }
    }
    out
}
/// `springWarnings(f)` as the JS array of `[key, { have, min }]`.
pub fn spring_warnings(f: &Value) -> Value {
    Value::Array(
        spring_warning_parts(f)
            .into_iter()
            .map(|(k, v)| json!([k, Value::Object(v.into_iter().map(|(a, b)| (a.to_string(), Value::String(b))).collect())]))
            .collect(),
    )
}
/// `springWords(f)`: the warnings in words.
pub fn spring_words(f: &Value) -> Vec<String> {
    spring_warning_parts(f)
        .into_iter()
        .map(|(k, v)| {
            let vars: Vec<(&str, F)> = v.into_iter().map(|(a, b)| (a, F::S(b))).collect();
            t(k, &vars)
        })
        .collect()
}
/// `usesSpring(part)`.
pub fn uses_spring(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::s(f, "type") == "hardware" && jv::s(f, "kind") == "spring")
}

fn area(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let [x, y] = p[i];
        let [u, v] = p[(i + 1) % p.len()];
        s += x * v - u * y;
    }
    s / 2.0
}
fn ccw(p: &[P2]) -> Vec<P2> {
    if area(p) < 0.0 { p.iter().rev().copied().collect() } else { p.to_vec() }
}
/// spring-mesh.js `springSolid(f, { M, T, poly, circle })`: the spring on z = 0, centred on the point. `res` = the part's Curves setting
/// (`circle(r)` is `res` points on a circle).
pub fn spring_solid(f: &Value, res: usize) -> Manifold {
    let shape = spring_shape(f);
    let circle = |r: f64| -> Vec<P2> {
        (0..res)
            .map(|i| {
                [
                    r * js::cos(2.0 * std::f64::consts::PI * i as f64 / res as f64),
                    r * js::sin(2.0 * std::f64::consts::PI * i as f64 / res as f64),
                ]
            })
            .collect()
    };
    let disc = |r: f64, x: f64, y: f64| -> Vec<P2> { circle(r).into_iter().map(|[u, v]| [u + x, v + y]).collect() };
    let poly = |loops: Vec<Vec<P2>>| CrossSection::new(&loops, FillRule::Positive);
    let piece = |a: &Piece| -> CrossSection {
        match a {
            Piece::Poly(p) => poly(vec![ccw(p)]),
            Piece::Ring { outer, inner } => {
                let mut i = disc(*inner, 0.0, 0.0);
                i.reverse();
                poly(vec![disc(*outer, 0.0, 0.0), i])
            }
            Piece::Disc { x, y, r } => poly(vec![disc(*r, *x, *y)]),
        }
    };
    let list: Vec<CrossSection> = shape.add.iter().map(piece).collect();
    let mut cs = CrossSection::batch_boolean(&list, OpType::Add);
    if let Some(c) = shape.clip {
        cs = cs.intersect(&piece(&Piece::Disc { x: 0.0, y: 0.0, r: c }));
    }
    for h in &shape.holes {
        cs = cs.subtract(&piece(&Piece::Disc { x: h.x, y: h.y, r: h.r }));
    }
    Manifold::extrude(&cs.to_polygons(), n(f, "thick"), 0, 0.0, [1.0, 1.0])
}
