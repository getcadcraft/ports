//! projecting-window.js — a window that stands out from its wall (0.14 MW.153): a box, a bay with angled sides or a bow, with a seat
//! board at the sill and a head board over it. Pure, model millimetres. `win` = width, height and face ('left' | 'right': the
//! outside); `wall` = its thickness and, in a CURVED wall (FX.1108), how far the outer and inner faces lie out of the straight line
//! square to the wall at the window's middle (`face_shift(x)`, `inner_shift(x)`; NaN where the curve is too tight).

use serde_json::{Map, Value as J};

use crate::draw::m;

pub const PROJECT_PSET: &str = "CadCraft_ProjectingWindow";
pub const PROJECT_KINDS: [&str; 3] = ["box", "bay", "bow"];
const IN: f64 = 25.4;
const RAD: f64 = std::f64::consts::PI / 180.0;
const EPS: f64 = 1e-6;
const OUT: [f64; 2] = [150.0, 1500.0];
const ANGLE: [f64; 2] = [15.0, 75.0];
const PANES: [f64; 2] = [3.0, 9.0];
const FRAME: [f64; 2] = [30.0, 150.0];
const FRONT: f64 = 300.0;
const GLASS: f64 = 20.0;
const SEAT: [f64; 2] = [10.0, 200.0];
const SEAT_IN: [f64; 2] = [0.0, 600.0];
const HEAD: [f64; 2] = [10.0, 400.0];
const OVER: [f64; 2] = [0.0, 400.0];
const PANE: [f64; 2] = [4.0, 60.0];
const SILL: [f64; 2] = [10.0, 200.0];
const SILL_OUT: [f64; 2] = [0.0, 150.0];
const SAMPLES: usize = 16;

/// `STYLE_ID`: /^pstyle-[A-Za-z0-9_$-]{1,60}$/
pub fn style_id_ok(s: &str) -> bool {
    match s.strip_prefix("pstyle-") {
        Some(r) => {
            (1..=60).contains(&r.chars().count()) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '-')
        }
        None => false,
    }
}

/// The settings with every figure filled in (`filled`), or as a caller holds them: a figure that is not a number is None.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Project {
    pub kind: String,
    pub out: Option<f64>,
    pub angle: Option<f64>,
    pub panes: Option<f64>,
    pub seat: Option<f64>,
    pub seat_in: Option<f64>,
    pub head: Option<f64>,
    pub over: Option<f64>,
    pub frame: Option<f64>,
    pub glass: Option<f64>,
    pub sill: Option<f64>,
    pub sill_out: Option<f64>,
    pub style: Option<String>,
}
impl Project {
    pub fn from_json(v: &J) -> Option<Project> {
        let kind = v.get("kind")?.as_str()?.to_string();
        let g = |k: &str| match v.get(k) {
            Some(J::Number(n)) => n.as_f64(),
            _ => None,
        };
        Some(Project {
            kind,
            out: g("out"),
            angle: g("angle"),
            panes: g("panes"),
            seat: g("seat"),
            seat_in: g("seatIn"),
            head: g("head"),
            over: g("over"),
            frame: g("frame"),
            glass: g("glass"),
            sill: g("sill"),
            sill_out: g("sillOut"),
            style: v.get("style").and_then(J::as_str).map(str::to_string),
        })
    }
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        o.insert("kind".into(), J::String(self.kind.clone()));
        for (k, v) in [
            ("out", self.out),
            ("angle", self.angle),
            ("panes", self.panes),
            ("seat", self.seat),
            ("seatIn", self.seat_in),
            ("head", self.head),
            ("over", self.over),
            ("frame", self.frame),
            ("glass", self.glass),
            ("sill", self.sill),
            ("sillOut", self.sill_out),
        ] {
            if let Some(v) = v {
                o.insert(k.into(), crate::jsv::jnum(v));
            }
        }
        if let Some(s) = &self.style {
            o.insert("style".into(), J::String(s.clone()));
        }
        J::Object(o)
    }
    fn f(v: Option<f64>) -> f64 {
        v.unwrap_or(f64::NAN)
    }
}

/// What the functions read of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct PWin {
    pub width: f64,
    pub height: f64,
    pub face_right: bool,
}
/// What they read of the wall.
#[derive(Clone, Copy)]
pub struct PWall<'a> {
    pub t: f64,
    pub face_shift: Option<&'a dyn Fn(f64) -> f64>,
    pub inner_shift: Option<&'a dyn Fn(f64) -> f64>,
}
impl<'a> PWall<'a> {
    pub fn plain(t: f64) -> PWall<'a> {
        PWall { t, face_shift: None, inner_shift: None }
    }
}

/// `PROJECT_DEFAULTS(imperial)` of one kind: (out, angle, panes) then the shared figures.
struct Defaults {
    out: f64,
    angle: f64,
    panes: f64,
    seat: f64,
    seat_in: f64,
    head: f64,
    over: f64,
    frame: f64,
    glass: f64,
    sill: f64,
    sill_out: f64,
}
fn defaults(kind: &str, imperial: bool) -> Defaults {
    let (out, angle, panes) = if imperial {
        match kind {
            "box" => (18.0 * IN, f64::NAN, f64::NAN),
            "bay" => (24.0 * IN, 45.0, f64::NAN),
            _ => (20.0 * IN, f64::NAN, 5.0),
        }
    } else {
        match kind {
            "box" => (450.0, f64::NAN, f64::NAN),
            "bay" => (600.0, 45.0, f64::NAN),
            _ => (500.0, f64::NAN, 5.0),
        }
    };
    if imperial {
        Defaults {
            out,
            angle,
            panes,
            seat: 1.5 * IN,
            seat_in: 0.0,
            head: 4.0 * IN,
            over: 2.0 * IN,
            frame: 2.5 * IN,
            glass: IN,
            sill: 0.0,
            sill_out: 1.25 * IN,
        }
    } else {
        Defaults {
            out,
            angle,
            panes,
            seat: 40.0,
            seat_in: 0.0,
            head: 100.0,
            over: 50.0,
            frame: 60.0,
            glass: 24.0,
            sill: 0.0,
            sill_out: 30.0,
        }
    }
}

fn numr(v: Option<f64>, r: [f64; 2], d: f64) -> f64 {
    match v {
        Some(v) if v >= r[0] - EPS && v <= r[1] + EPS => v,
        _ => d,
    }
}
fn own(v: Option<f64>, d: f64) -> f64 {
    match v {
        Some(v) if v.is_finite() => v,
        _ => d,
    }
}

/// `filled(p)`: the settings with every figure filled in (a figure out of its range falls back to the starting one).
pub fn filled(p: &Project) -> Option<Project> {
    if !PROJECT_KINDS.contains(&p.kind.as_str()) {
        return None;
    }
    let d = defaults(&p.kind, false);
    let mut out = Project { kind: p.kind.clone(), out: Some(own(p.out, d.out)), ..Project::default() };
    if p.kind == "bay" {
        out.angle = Some(own(p.angle, d.angle));
    }
    if p.kind == "bow" {
        out.panes = Some(own(p.panes, d.panes));
    }
    out.seat = Some(numr(p.seat, SEAT, d.seat));
    out.seat_in = Some(numr(p.seat_in, SEAT_IN, d.seat_in));
    out.head = Some(numr(p.head, HEAD, d.head));
    out.over = Some(numr(p.over, OVER, d.over));
    out.frame = Some(match p.frame {
        Some(v) if v.is_finite() => v,
        _ => d.frame,
    });
    out.glass = Some(numr(p.glass, PANE, d.glass));
    out.sill = Some(if p.sill == Some(0.0) { 0.0 } else { numr(p.sill, SILL, d.sill) });
    out.sill_out = Some(numr(p.sill_out, SILL_OUT, d.sill_out));
    if let Some(s) = &p.style
        && style_id_ok(s)
    {
        out.style = Some(s.clone());
    }
    Some(out)
}

/// `keepFigures(p)`: the settings as a style keeps them: every figure, no style id.
pub fn keep_figures(p: &Project) -> Option<Project> {
    let mut f = filled(p)?;
    f.style = None;
    Some(f)
}

/// `maxOut(kind, win, angle)`: the furthest this kind can stand out from a window this wide (mm).
pub fn max_out(kind: &str, win: &PWin, angle: f64) -> f64 {
    if kind == "bay" {
        return m::min(OUT[1], (win.width - FRONT) / 2.0 * m::tan(angle * RAD));
    }
    if kind == "bow" {
        return m::min(OUT[1], win.width / 2.0);
    }
    OUT[1]
}

type Pt = [f64; 2];

fn ring(s: &Project, w: f64) -> Vec<Pt> {
    let out = Project::f(s.out);
    if s.kind == "box" {
        return vec![[0.0, 0.0], [0.0, out], [w, out], [w, 0.0]];
    }
    if s.kind == "bay" {
        let angle = Project::f(s.angle);
        let d = if angle == 90.0 { 0.0 } else { out / m::tan(angle * RAD) };
        return vec![[0.0, 0.0], [d, out], [w - d, out], [w, 0.0]];
    }
    let half = w / 2.0;
    let r = (half * half + out * out) / (2.0 * out);
    let cy = out - r;
    let th = m::atan2(half, r - out);
    let panes = Project::f(s.panes);
    let mut pts = Vec::new();
    let mut i = 0.0;
    while i <= panes {
        let a = -th + 2.0 * th * i / panes;
        pts.push(if i == 0.0 {
            [0.0, 0.0]
        } else if i == panes {
            [w, 0.0]
        } else {
            [half + r * m::sin(a), cy + r * m::cos(a)]
        });
        i += 1.0;
    }
    pts
}

#[derive(Clone, Debug)]
struct Side {
    a: Pt,
    b: Pt,
    length: f64,
    u: Pt,
    normal: Pt,
}
fn sides(pts: &[Pt]) -> Vec<Side> {
    let mut out = Vec::new();
    for (i, a) in pts.iter().enumerate() {
        let Some(b) = pts.get(i + 1) else { break };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = m::hypot(dx, dy);
        let u = [dx / length, dy / length];
        out.push(Side { a: *a, b: *b, length, u, normal: [-u[1], u[0]] });
    }
    out
}
fn shortest(pts: &[Pt]) -> f64 {
    m::min_of(sides(pts).iter().map(|f| f.length))
}

/// What `refusal` says.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub why: &'static str,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub need: Option<f64>,
}
impl Refusal {
    fn why(why: &'static str) -> Refusal {
        Refusal { why, min: None, max: None, need: None }
    }
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        o.insert("why".into(), J::String(self.why.into()));
        for (k, v) in [("min", self.min), ("max", self.max), ("need", self.need)] {
            if let Some(v) = v {
                o.insert(k.into(), crate::jsv::jnum(v));
            }
        }
        J::Object(o)
    }
}

/// `refusal(p, win, wall)`: None, or why not.
pub fn refusal(p: &Project, win: &PWin, wall: Option<&PWall<'_>>) -> Option<Refusal> {
    let Some(s) = filled(p) else { return Some(Refusal::why("kind")) };
    let [lo, hi] = OUT;
    if let Some(v) = p.sill
        && v != 0.0
        && !(v >= SILL[0] - EPS && v <= SILL[1] + EPS)
    {
        return Some(Refusal { why: "sill", min: Some(SILL[0]), max: Some(SILL[1]), need: None });
    }
    if let Some(v) = p.sill_out
        && !(v >= SILL_OUT[0] - EPS && v <= SILL_OUT[1] + EPS)
    {
        return Some(Refusal { why: "sillOut", min: Some(SILL_OUT[0]), max: Some(SILL_OUT[1]), need: None });
    }
    let frame = Project::f(s.frame);
    if !(frame >= FRAME[0] - EPS && frame <= FRAME[1] + EPS) {
        return Some(Refusal { why: "frame", min: Some(FRAME[0]), max: Some(FRAME[1]), need: None });
    }
    if s.kind == "bay" {
        let a = Project::f(s.angle);
        if !(a >= ANGLE[0] && a <= ANGLE[1]) {
            return Some(Refusal { why: "angle", min: Some(ANGLE[0]), max: Some(ANGLE[1]), need: None });
        }
    }
    if s.kind == "bow" {
        let n = Project::f(s.panes);
        if !(n.fract() == 0.0 && n >= PANES[0] && n <= PANES[1]) {
            return Some(Refusal { why: "panes", min: Some(PANES[0]), max: Some(PANES[1]), need: None });
        }
    }
    let most = max_out(&s.kind, win, s.angle.unwrap_or(f64::NAN));
    if s.kind != "box" && most < lo - EPS {
        return Some(Refusal { why: if s.kind == "bay" { "front" } else { "bow" }, min: None, max: Some(0.0), need: None });
    }
    let out = Project::f(s.out);
    if !(out >= lo - EPS && out <= hi + EPS) {
        return Some(Refusal { why: "out", min: Some(lo), max: Some(m::min(hi, most)), need: None });
    }
    if out > most + EPS {
        return Some(Refusal { why: if s.kind == "bay" { "front" } else { "bow" }, min: None, max: Some(most), need: None });
    }
    let need = 2.0 * frame + GLASS;
    if shortest(&ring(&s, win.width)) < need - EPS || win.height < need {
        return Some(Refusal { why: "side", min: None, max: None, need: Some(need) });
    }
    if let Some(sh) = wall.and_then(|w| w.face_shift) {
        let over = Project::f(s.over);
        let reach = 2.0 * over;
        let wd = win.width;
        let mut top = f64::NEG_INFINITY;
        let mut bad = false;
        for i in 0..=24 {
            let v = sh(-reach + (wd + 2.0 * reach) * f64::from(i) / 24.0);
            if !v.is_finite() {
                bad = true;
            } else {
                top = m::max(top, v);
            }
        }
        let inner = |x: f64| -> f64 { wall.and_then(|w| w.inner_shift).map_or(0.0, |f| f(x)) };
        if bad || !inner(0.0).is_finite() || !inner(wd).is_finite() {
            return Some(Refusal { why: "curve", min: None, max: Some(0.0), need: None });
        }
        if out - top < OUT[0] - EPS {
            return Some(Refusal { why: "curve", min: None, max: Some(m::max(0.0, (out - top).floor())), need: Some(OUT[0]) });
        }
    }
    None
}

/// `cleanProject(p, win, wall)`: the settings, or None when there is a refusal.
pub fn clean_project(p: &Project, win: &PWin, wall: Option<&PWall<'_>>) -> Option<Project> {
    if refusal(p, win, wall).is_some() { None } else { filled(p) }
}

/// `fitProject(p, win, wall)`: the settings made to fit `win` (a resized window): (project, cut).
pub fn fit_project(p: &Project, win: &PWin, wall: Option<&PWall<'_>>) -> (Option<Project>, bool) {
    let Some(s) = filled(p) else { return (None, false) };
    if refusal(&s, win, wall).is_none() {
        return (Some(s), false);
    }
    let mut q = s.clone();
    let most = max_out(&q.kind, win, q.angle.unwrap_or(f64::NAN));
    if Project::f(q.out) > most {
        q.out = Some((most + EPS).floor());
    }
    if q.kind == "bow" {
        while Project::f(q.panes) > PANES[0] && refusal(&q, win, wall).is_some_and(|r| r.why == "side") {
            q.panes = Some(Project::f(q.panes) - 1.0);
        }
    }
    if refusal(&q, win, wall).is_some() { (None, true) } else { (Some(q), true) }
}

/// `footprint(p, win)`
pub fn footprint(p: &Project, win: &PWin) -> Vec<Pt> {
    match clean_project(p, win, None) {
        Some(s) => ring(&s, win.width),
        None => Vec::new(),
    }
}
/// One side of a footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct Facet {
    pub a: Pt,
    pub b: Pt,
    pub length: f64,
    pub normal: Pt,
}
/// `facets(p, win)`
pub fn facets(p: &Project, win: &PWin) -> Vec<Facet> {
    sides(&footprint(p, win)).into_iter().map(|f| Facet { a: f.a, b: f.b, length: f.length, normal: f.normal }).collect()
}
/// `glassArea(p, win)`
pub fn glass_area(p: &Project, win: &PWin) -> f64 {
    let Some(s) = clean_project(p, win, None) else { return 0.0 };
    let fr = Project::f(s.frame);
    sides(&ring(&s, win.width)).iter().fold(0.0, |sum, f| sum + (f.length - 2.0 * fr) * (win.height - 2.0 * fr))
}

fn near(a: Pt, b: Pt) -> bool {
    m::hypot(a[0] - b[0], a[1] - b[1]) < 0.01
}
fn tidy(poly: Vec<Pt>) -> Vec<Pt> {
    let n = poly.len();
    let mut q: Vec<Pt> = poly.iter().enumerate().filter(|(i, a)| !near(**a, poly[(i + 1) % n])).map(|(_, a)| *a).collect();
    let mut i: isize = 0;
    while q.len() > 3 && (i as usize) < q.len() {
        let l = q.len();
        let iu = i as usize;
        let a = q[(iu + l - 1) % l];
        let b = q[iu];
        let c = q[(iu + 1) % l];
        if ((b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])).abs() < 0.01 * m::max(1.0, m::hypot(c[0] - a[0], c[1] - a[1])) {
            q.remove(iu);
            i -= 1;
        }
        i += 1;
    }
    q
}
fn clip(poly: &[Pt], f: &dyn Fn(Pt) -> f64) -> Vec<Pt> {
    let mut out = Vec::new();
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let (fa, fb) = (f(a), f(b));
        if fa >= -EPS {
            out.push(a);
        }
        if (fa > EPS && fb < -EPS) || (fa < -EPS && fb > EPS) {
            let k = fa / (fa - fb);
            out.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
        }
    }
    tidy(out)
}
/// `polyArea(poly)`
pub fn poly_area(poly: &[Pt]) -> f64 {
    let n = poly.len();
    poly.iter().enumerate().fold(0.0, |s, (i, a)| {
        let b = poly[(i + 1) % n];
        s + a[0] * b[1] - b[0] * a[1]
    }) / 2.0
}
fn at(f: &Side, along: f64, inward: f64) -> Pt {
    [f.a[0] + f.u[0] * along - f.normal[0] * inward, f.a[1] + f.u[1] * along - f.normal[1] * inward]
}
fn line_meet(p: Pt, u: Pt, q: Pt, v: Pt) -> Option<Pt> {
    let d = u[0] * v[1] - u[1] * v[0];
    if d.abs() < EPS {
        return None;
    }
    let k = ((q[0] - p[0]) * v[1] - (q[1] - p[1]) * v[0]) / d;
    Some([p[0] + u[0] * k, p[1] + u[1] * k])
}
fn corner_post(f: &Side, g: &Side, fr: f64) -> Vec<Pt> {
    let p1 = at(f, f.length - fr, fr);
    let p2 = at(g, fr, fr);
    let mid = line_meet(p1, f.u, p2, g.u);
    let mut pts = vec![at(f, f.length - fr, 0.0), at(f, f.length, 0.0), at(g, fr, 0.0), p2];
    if let Some(m) = mid {
        pts.push(m);
    }
    pts.push(p1);
    tidy(pts)
}
fn shifted(pts: &[Pt], by: f64) -> Vec<Pt> {
    let fs = sides(pts);
    let off: Vec<(Pt, Pt)> = fs.iter().map(|f| ([f.a[0] + f.normal[0] * by, f.a[1] + f.normal[1] * by], f.u)).collect();
    let mut out = Vec::new();
    let Some(first) = off.first() else { return out };
    out.push(line_meet(first.0, first.1, [0.0, 0.0], [1.0, 0.0]).unwrap_or(first.0));
    for i in 0..off.len().saturating_sub(1) {
        let next = off[i + 1];
        out.push(line_meet(off[i].0, off[i].1, next.0, next.1).unwrap_or(next.0));
    }
    let (Some(last), Some(lf)) = (off.last(), fs.last()) else { return out };
    out.push(line_meet(last.0, last.1, [0.0, 0.0], [1.0, 0.0]).unwrap_or([last.0[0] + last.1[0] * lf.length, 0.0]));
    out
}
fn grown(pts: &[Pt], by: f64, w: f64) -> Vec<Pt> {
    if by <= 0.0 || by.is_nan() {
        return pts.to_vec();
    }
    let out = shifted(pts, by);
    let a = clip(&out, &|q| q[0] + 2.0 * by);
    clip(&a, &|q| w + 2.0 * by - q[0])
}
struct SillRing {
    outer: Vec<Pt>,
    inner: Vec<Pt>,
}
fn sill_ring(s: &Project, w: f64) -> SillRing {
    let pts = ring(s, w);
    SillRing { outer: shifted(&pts, Project::f(s.sill_out)), inner: shifted(&pts, -Project::f(s.frame)) }
}
fn sample(f: &dyn Fn(f64) -> f64, x0: f64, x1: f64, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| {
            let x = x0 + (x1 - x0) * (i as f64) / (n as f64);
            [x, f(x)]
        })
        .collect()
}
fn above_curve(poly: Vec<Pt>, curve: &[Pt]) -> Vec<Pt> {
    let mut q = poly;
    let mut i = 0;
    while i + 1 < curve.len() && q.len() >= 3 {
        let [x0, y0] = curve[i];
        let [x1, y1] = curve[i + 1];
        let mm = (y1 - y0) / (x1 - x0);
        q = clip(&q, &|pt| pt[1] - y0 - mm * (pt[0] - x0));
        i += 1;
    }
    q
}

/// One solid of a projecting window: its part, its tag ('frame' | 'glass' | 'board'), its outline (along, across) and its heights.
#[derive(Clone, Debug, PartialEq)]
pub struct PSolid {
    pub part: &'static str,
    pub tag: &'static str,
    pub pts: Vec<Pt>,
    pub z0: f64,
    pub z1: f64,
}

/// `projectSolids(p, win, wall)`
pub fn project_solids(p: &Project, win: &PWin, wall: &PWall<'_>) -> Vec<PSolid> {
    let Some(s) = clean_project(p, win, Some(wall)) else { return Vec::new() };
    let (w, h) = (win.width, win.height);
    let fr = Project::f(s.frame);
    let sgn = if win.face_right { -1.0 } else { 1.0 };
    let face = wall.t / 2.0;
    let mw = |q: Pt| -> Pt { [q[0], sgn * (face + q[1])] };
    let pts = ring(&s, w);
    let fs = sides(&pts);
    let mut out: Vec<PSolid> = Vec::new();
    let add = |out: &mut Vec<PSolid>, part: &'static str, tag: &'static str, poly: Vec<Pt>, z0: f64, z1: f64| {
        let mut q: Vec<Pt> = poly.iter().map(|p| mw(*p)).collect();
        if q.len() < 3 || !(z1 - z0 > EPS) || poly_area(&q).abs() < 1.0 {
            return;
        }
        if poly_area(&q) < 0.0 {
            q.reverse();
        }
        out.push(PSolid { part, tag, pts: q, z0, z1 });
    };
    let outside = |poly: Vec<Pt>| -> Vec<Pt> { clip(&poly, &|q| q[1]) };
    let strip = |f: &Side, x0: f64, x1: f64, y0: f64, y1: f64| -> Vec<Pt> {
        outside(vec![at(f, x0, y0), at(f, x1, y0), at(f, x1, y1), at(f, x0, y1)])
    };
    let Some(f0) = fs.first() else { return out };
    add(&mut out, "post", "frame", strip(f0, 0.0, fr, 0.0, fr), 0.0, h);
    for i in 0..fs.len().saturating_sub(1) {
        add(&mut out, "post", "frame", outside(corner_post(&fs[i], &fs[i + 1], fr)), 0.0, h);
    }
    let Some(z) = fs.last() else { return out };
    add(&mut out, "post", "frame", strip(z, z.length - fr, z.length, 0.0, fr), 0.0, h);
    let glass = Project::f(s.glass);
    for f in &fs {
        add(&mut out, "rail", "frame", strip(f, fr, f.length - fr, 0.0, fr), 0.0, fr);
        add(&mut out, "rail", "frame", strip(f, fr, f.length - fr, 0.0, fr), h - fr, h);
        let g = m::min(glass, fr);
        let y = (fr - g) / 2.0;
        add(&mut out, "pane", "glass", strip(f, fr, f.length - fr, y, y + g), fr, h - fr);
    }
    let fsh = wall.face_shift;
    let ish = wall.inner_shift;
    let (seat, seat_in, over, head_t, sill) =
        (Project::f(s.seat), Project::f(s.seat_in), Project::f(s.over), Project::f(s.head), Project::f(s.sill));
    let back: Vec<Pt> = match ish {
        Some(ish) => {
            let mut v = sample(ish, 0.0, w, SAMPLES);
            v.reverse();
            v.into_iter().map(|[x, d]| [x, -(wall.t + seat_in) + d]).collect()
        }
        None => vec![[w, -(wall.t + seat_in)], [0.0, -(wall.t + seat_in)]],
    };
    let mut seat_poly = pts.clone();
    seat_poly.extend(back);
    add(&mut out, "seat", "board", seat_poly, -seat, 0.0);
    if sill > 0.0 {
        let r = sill_ring(&s, w);
        let mut poly = r.outer;
        let mut inner = r.inner;
        inner.reverse();
        poly.extend(inner);
        add(&mut out, "sill", "board", poly, -sill, 0.0);
    }
    let head = grown(&pts, over, w);
    let head_poly = match fsh {
        Some(fsh) if m::max_of(sample(fsh, -2.0 * over, w + 2.0 * over, SAMPLES).iter().map(|c| c[1])) > 0.5 => {
            above_curve(head.clone(), &sample(fsh, -2.0 * over, w + 2.0 * over, SAMPLES))
        }
        _ => head.clone(),
    };
    add(&mut out, "head", "board", head_poly, h, h + head_t);
    if let Some(fsh) = fsh
        && m::min_of([fsh(0.0), fsh(w), fsh(-2.0 * over), fsh(w + 2.0 * over)]) < -0.5
    {
        let reach_back = |x0: f64, x1: f64| -> Vec<Pt> {
            let mut v = vec![[x0, 0.0], [x1, 0.0]];
            let mut sm = sample(fsh, x0, x1, 6);
            sm.reverse();
            v.extend(sm);
            v
        };
        add(&mut out, "jamb", "frame", reach_back(0.0, fr), 0.0, h);
        add(&mut out, "jamb", "frame", reach_back(w - fr, w), 0.0, h);
        let xs: Vec<f64> = head.iter().filter(|q| q[1].abs() < 0.01).map(|q| q[0]).collect();
        if xs.len() >= 2 {
            add(&mut out, "head", "board", reach_back(m::min_of(xs.iter().copied()), m::max_of(xs.iter().copied())), h, h + head_t);
        }
    }
    out
}

type Seg = [Pt; 2];
/// `projectPlan`'s result: line segments.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PPlan {
    pub outline: Vec<Seg>,
    pub legs: Vec<Seg>,
    pub glass: Vec<Seg>,
    pub seat: Vec<Seg>,
    pub sill: Vec<Seg>,
}

/// `projectPlan(p, win, wall)`
pub fn project_plan(p: &Project, win: &PWin, wall: &PWall<'_>) -> PPlan {
    let Some(s) = clean_project(p, win, Some(wall)) else { return PPlan::default() };
    let w = win.width;
    let sgn = if win.face_right { -1.0 } else { 1.0 };
    let face = wall.t / 2.0;
    let mw = |q: Pt| -> Pt { [q[0], sgn * (face + q[1])] };
    let pts = ring(&s, w);
    let fs = sides(&pts);
    let seg = |a: Pt, b: Pt| -> Seg { [mw(a), mw(b)] };
    let frame = Project::f(s.frame);
    let seat_in = Project::f(s.seat_in);
    let mut out = PPlan {
        outline: fs.iter().map(|f| seg(f.a, f.b)).collect(),
        glass: fs.iter().map(|f| seg(at(f, frame, frame / 2.0), at(f, f.length - frame, frame / 2.0))).collect(),
        ..PPlan::default()
    };
    if let Some(fsh) = wall.face_shift
        && fsh(0.0) < -0.5
    {
        out.legs = vec![seg([0.0, 0.0], [0.0, fsh(0.0)]), seg([w, 0.0], [w, fsh(w)])];
    }
    if Project::f(s.sill) > 0.0 {
        let o = sill_ring(&s, w).outer;
        out.sill = o.windows(2).map(|ab| seg(ab[0], ab[1])).collect();
    }
    if seat_in > 0.0 {
        out.seat = match wall.inner_shift {
            Some(ish) => {
                let c: Vec<Pt> = sample(ish, 0.0, w, SAMPLES).into_iter().map(|[x, d]| [x, -(wall.t + seat_in) + d]).collect();
                let mut v = vec![seg([0.0, -wall.t + ish(0.0)], c[0])];
                for i in 1..c.len() {
                    v.push(seg(c[i - 1], c[i]));
                }
                v.push(seg(c[c.len() - 1], [w, -wall.t + ish(w)]));
                v
            }
            None => vec![
                seg([0.0, -wall.t], [0.0, -(wall.t + seat_in)]),
                seg([0.0, -(wall.t + seat_in)], [w, -(wall.t + seat_in)]),
                seg([w, -(wall.t + seat_in)], [w, -wall.t]),
            ],
        };
    }
    out
}
