//! res-roofcurved.js (MW.367, the JavaScript 0.17.0 `app/res-roofcurved.js`): the pure maths of three roof shapes: a barrel (arched)
//! roof over a rectangle, a mansard profile (two slopes a side) and a glazed roof (panes between bars), a roof from a drawn profile
//! (MW.1054) and the glazing of pitched planes (MW.613). No DOM, no IFC. Plan millimetres, angles in degrees. An error is the
//! catalog key the JavaScript returns as `{ error }`.
//!
//! The `underside(p)` closures of the JavaScript are methods here: [`Barrel::underside`], [`ProfileRoof::underside`].

#![allow(clippy::arithmetic_side_effects)]

use serde_json::Value as J;

use crate::arch_profiles::{LoopPoint, flatten_loop};
use crate::js;
use crate::jsv::{get, num, truthy};

const D2R: f64 = std::f64::consts::PI / 180.0;
type V2 = [f64; 2];

/// `{ x0, y0, x1, y1 }`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// The first argument of `barrelRoof` / `profileRoof`: a rectangle or a four-point outline.
#[derive(Clone, Debug)]
pub enum RectIn {
    Rect(Rect),
    Poly(Vec<V2>),
}

fn min_of(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, js::min)
}
fn max_of(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, js::max)
}
/// `isRectangle(poly)`: four points, every corner a right angle
pub fn is_rectangle(poly: &[V2]) -> bool {
    if poly.len() != 4 {
        return false;
    }
    for i in 0..4 {
        let (a, b, c) = (poly[i], poly[(i + 1) % 4], poly[(i + 2) % 4]);
        let d = (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]);
        if d.abs() > 1e-6 * (b[0] - a[0]).hypot(b[1] - a[1]) * (c[0] - b[0]).hypot(c[1] - b[1]) {
            return false;
        }
    }
    true
}
fn rect_of(rect: &RectIn, err: &'static str) -> Result<Rect, &'static str> {
    match rect {
        RectIn::Rect(r) => Ok(*r),
        RectIn::Poly(p) => {
            if !is_rectangle(p) {
                return Err(err);
            }
            let xs = || p.iter().map(|q| q[0]);
            let ys = || p.iter().map(|q| q[1]);
            Ok(Rect { x0: min_of(xs()), x1: max_of(xs()), y0: min_of(ys()), y1: max_of(ys()) })
        }
    }
}
/// `along`: `Some("x" | "y")` the direction the barrel runs; the default is the long side.
fn dir_of(along: Option<&str>, w: f64, h: f64) -> &str {
    match along {
        Some(a) if !a.is_empty() => a,
        _ => {
            if w >= h {
                "x"
            } else {
                "y"
            }
        }
    }
}

/// The options of `barrelRoof`. `rise`, `radius` are NaN where not given.
#[derive(Clone, Debug)]
pub struct BarrelOpts {
    pub rise: f64,
    pub radius: f64,
    pub along: Option<String>,
    pub thickness: f64,
    pub curves: f64,
    pub eave: f64,
}
impl Default for BarrelOpts {
    fn default() -> Self {
        BarrelOpts { rise: f64::NAN, radius: f64::NAN, along: None, thickness: 200.0, curves: 12.0, eave: 0.0 }
    }
}
/// A barrel roof (`barrelRoof`'s result).
#[derive(Clone, Debug)]
pub struct Barrel {
    pub eave: f64,
    pub eave_run: f64,
    pub eave_drop: f64,
    pub z_edge: f64,
    pub radius: f64,
    pub rise: f64,
    pub span: f64,
    pub length: f64,
    pub along: String,
    pub half_angle: f64,
    pub arc_length: f64,
    pub area: f64,
    pub facets: usize,
    pub facet_area: f64,
    pub thickness: f64,
    pub section: Vec<V2>,
    rect: Rect,
    cx: f64,
    half: f64,
}
impl Barrel {
    /// `underside(p)`: the height of the roof's underside at a plan point, `None` outside the roof
    pub fn underside(&self, p: V2) -> Option<f64> {
        let x = self.along == "x";
        let (a, l) = if x { (p[1], p[0]) } else { (p[0], p[1]) };
        let (lo, hi) = if x { (self.rect.x0, self.rect.x1) } else { (self.rect.y0, self.rect.y1) };
        let c = a - self.cx;
        if l < lo - 1e-6 || l > hi + 1e-6 || c.abs() > self.span / 2.0 + self.eave_run + 1e-6 {
            return None;
        }
        if c.abs() > self.span / 2.0 {
            return Some(self.z_edge - (c.abs() - self.span / 2.0) * self.half.tan());
        }
        Some(js::max(0.0, self.radius * self.radius - c * c).sqrt() - (self.radius - self.rise))
    }
}
/// `barrelRoof(rect, { rise | radius, along, thickness, curves, eave })`
pub fn barrel_roof(rect: &RectIn, o: &BarrelOpts) -> Result<Barrel, &'static str> {
    let r = rect_of(rect, "res.err.barrelrect")?;
    let (w, h0) = (r.x1 - r.x0, r.y1 - r.y0);
    if !(w > 0.0 && h0 > 0.0) {
        return Err("res.err.barrelrect");
    }
    let dir = dir_of(o.along.as_deref(), w, h0).to_string();
    let (span, length) = if dir == "x" { (h0, w) } else { (w, h0) };
    let mut h = o.rise;
    if !(h > 0.0) && o.radius > 0.0 {
        if o.radius < span / 2.0 - 1e-6 {
            return Err("res.err.barrelradius");
        }
        h = o.radius - (o.radius * o.radius - span * span / 4.0).sqrt();
    }
    if !(h > 0.0) {
        return Err("res.err.barrelrise");
    }
    if h > span / 2.0 + 1e-6 {
        return Err("res.err.barrelrise");
    }
    h = js::min(h, span / 2.0);
    let rr = (span * span / 4.0 + h * h) / (2.0 * h);
    let half = if h >= span / 2.0 - 1e-9 { std::f64::consts::PI / 2.0 } else { (span / (2.0 * rr)).asin() };
    let arc_length = 2.0 * rr * half;
    let n = js::max(2.0, js::round(o.curves)) as usize;
    let mut section: Vec<V2> = Vec::new();
    for i in 0..=n {
        let a = -half + (2.0 * half * i as f64) / n as f64;
        section.push([rr * a.sin(), rr * a.cos() - (rr - h)]);
    }
    let mut chord = 0.0;
    for i in 0..n {
        chord += (section[i + 1][0] - section[i][0]).hypot(section[i + 1][1] - section[i][1]);
    }
    let ev = if half < std::f64::consts::PI / 2.0 - 1e-6 && o.eave > 0.0 { o.eave } else { 0.0 };
    let ex = ev * half.cos();
    let z_edge = rr * half.cos() - (rr - h);
    let cx = if dir == "x" { (r.y0 + r.y1) / 2.0 } else { (r.x0 + r.x1) / 2.0 };
    Ok(Barrel {
        eave: ev,
        eave_run: ex,
        eave_drop: ev * half.sin(),
        z_edge,
        radius: rr,
        rise: h,
        span,
        length,
        along: dir,
        half_angle: half / D2R,
        arc_length,
        area: arc_length * length,
        facets: n,
        facet_area: chord * length,
        thickness: o.thickness,
        section,
        rect: r,
        cx,
        half,
    })
}

/// `sectionOfProfile`'s result: `section` = `[t, z]` (t 0..1 across the drawn width, z in mm from the LOWER end), `width`, `rise`.
#[derive(Clone, Debug)]
pub struct ProfileSection {
    pub section: Vec<V2>,
    pub width: f64,
    pub rise: f64,
}
/// `sectionOfProfile(loop)`: the upper line of a drawn profile (a closed loop of `{ x, y, bulge }`): from the leftmost point to the
/// rightmost one, the chain that runs over the top, arcs cut into chords
pub fn section_of_profile(lp: &[LoopPoint]) -> Result<ProfileSection, &'static str> {
    if lp.len() < 3 {
        return Err("res.err.profilegone");
    }
    let pts = flatten_loop(lp, 10.0);
    let n = pts.len();
    let x0 = min_of(pts.iter().map(|p| p[0]));
    let x1 = max_of(pts.iter().map(|p| p[0]));
    let width = x1 - x0;
    if !(width > 1e-6) {
        return Err("res.err.profilefold");
    }
    let tol = 1e-6 * js::max(1.0, width);
    let (mut l, mut r): (Option<usize>, Option<usize>) = (None, None);
    for (i, p) in pts.iter().enumerate() {
        if (p[0] - x0).abs() <= tol && l.is_none_or(|l| p[1] > pts[l][1]) {
            l = Some(i);
        }
        if (p[0] - x1).abs() <= tol && r.is_none_or(|r| p[1] > pts[r][1]) {
            r = Some(i);
        }
    }
    let (Some(l), Some(r)) = (l, r) else { return Err("res.err.profilefold") };
    let chain = |dir: i64| -> Vec<V2> {
        let mut c = vec![pts[l]];
        let mut i = l;
        while i != r {
            i = (((i as i64 + dir + n as i64) % n as i64) + n as i64) as usize % n;
            c.push(pts[i]);
        }
        c
    };
    let sum = |c: &[V2]| -> f64 {
        let mut a = 0.0;
        for i in 0..c.len().saturating_sub(1) {
            a += (c[i + 1][0] - c[i][0]) * (c[i + 1][1] + c[i][1]) / 2.0;
        }
        a
    };
    let (a, b) = (chain(1), chain(-1));
    let up = if sum(&a) >= sum(&b) { a } else { b };
    for i in 0..up.len().saturating_sub(1) {
        if !(up[i + 1][0] - up[i][0] > tol) {
            return Err("res.err.profilefold");
        }
    }
    if up.len() < 2 {
        return Err("res.err.profilegone");
    }
    let base = js::min(up[0][1], up[up.len() - 1][1]);
    let section: Vec<V2> = up.iter().map(|p| [(p[0] - x0) / width, p[1] - base]).collect();
    let rise = max_of(section.iter().map(|q| q[1]));
    Ok(ProfileSection { section, width, rise })
}

/// The options of `profileRoof`.
#[derive(Clone, Debug)]
pub struct ProfileOpts {
    pub section: Vec<V2>,
    pub along: Option<String>,
    pub thickness: f64,
    pub eave: f64,
    pub flip: bool,
}
/// One end of a profile roof's eave: the run, the length, the drop, the height and the slope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eave {
    pub run: f64,
    pub len: f64,
    pub drop: f64,
    pub z: f64,
    pub slope: f64,
}
/// A roof from a drawn profile (`profileRoof`'s result).
#[derive(Clone, Debug)]
pub struct ProfileRoof {
    pub rise: f64,
    pub span: f64,
    pub length: f64,
    pub along: String,
    pub arc_length: f64,
    pub area: f64,
    pub facets: usize,
    pub facet_area: f64,
    pub thickness: f64,
    pub section: Vec<V2>,
    pub eaves: [Eave; 2],
    pub eave: f64,
    pub eave_run: f64,
    pub eave_drop: f64,
    pub z_edge: f64,
    rect: Rect,
    cx: f64,
}
impl ProfileRoof {
    fn z_at(&self, c: f64) -> f64 {
        let pts = &self.section;
        let e = &self.eaves;
        if c < pts[0][0] {
            let run = if e[0].run == 0.0 { 1.0 } else { e[0].run };
            return e[0].z + (c - (pts[0][0] - e[0].run)) * ((pts[0][1] - e[0].z) / run);
        }
        let last = pts[pts.len() - 1];
        if c > last[0] {
            let run = if e[1].run == 0.0 { 1.0 } else { e[1].run };
            return last[1] + (c - last[0]) * ((e[1].z - last[1]) / run);
        }
        for i in 0..pts.len() - 1 {
            if c <= pts[i + 1][0] + 1e-9 {
                let (a, b) = (pts[i], pts[i + 1]);
                return a[1] + (b[1] - a[1]) * (c - a[0]) / (b[0] - a[0]);
            }
        }
        last[1]
    }
    /// `underside(p)`: the height of the roof's underside at a plan point, `None` outside the roof
    pub fn underside(&self, p: V2) -> Option<f64> {
        let x = self.along == "x";
        let (a, l) = if x { (p[1], p[0]) } else { (p[0], p[1]) };
        let (lo, hi) = if x { (self.rect.x0, self.rect.x1) } else { (self.rect.y0, self.rect.y1) };
        let c = a - self.cx;
        if l < lo - 1e-6
            || l > hi + 1e-6
            || c < -self.span / 2.0 - self.eaves[0].run - 1e-6
            || c > self.span / 2.0 + self.eaves[1].run + 1e-6
        {
            return None;
        }
        Some(self.z_at(c))
    }
}
/// `profileRoof(rect, { section, along, thickness, eave, flip })`: a roof whose section is a drawn line, over a rectangle. The line
/// is the underside; the roof lies above it by `thickness`. `flip` turns it left to right. `eave` = the horizontal overhang past each
/// long wall, the line going on along its end segment's slope (none when steeper than 80°).
pub fn profile_roof(rect: &RectIn, o: &ProfileOpts) -> Result<ProfileRoof, &'static str> {
    let r = rect_of(rect, "res.err.profilerect")?;
    let (w, h0) = (r.x1 - r.x0, r.y1 - r.y0);
    if !(w > 0.0 && h0 > 0.0) {
        return Err("res.err.profilerect");
    }
    let section = &o.section;
    if section.len() < 2 {
        return Err("res.err.profilegone");
    }
    for i in 0..section.len() - 1 {
        if !(section[i + 1][0] - section[i][0] > 1e-9) {
            return Err("res.err.profilefold");
        }
    }
    let dir = dir_of(o.along.as_deref(), w, h0).to_string();
    let (span, length) = if dir == "x" { (h0, w) } else { (w, h0) };
    let mut sec: Vec<V2> = section.clone();
    if o.flip {
        sec.reverse();
        sec = sec.into_iter().map(|q| [1.0 - q[0], q[1]]).collect();
    }
    let pts: Vec<V2> = sec.iter().map(|q| [(q[0] - 0.5) * span, q[1]]).collect();
    let rise = max_of(pts.iter().map(|q| q[1]));
    let mut arc_length = 0.0;
    for i in 0..pts.len() - 1 {
        arc_length += (pts[i + 1][0] - pts[i][0]).hypot(pts[i + 1][1] - pts[i][1]);
    }
    let ev = js::max(0.0, o.eave);
    let end = |a: V2, b: V2, sgn: f64| -> Eave {
        let dx = (b[0] - a[0]).abs();
        let dz = b[1] - a[1];
        if !(ev > 0.0) || dz.abs().atan2(dx) > 80.0 * D2R {
            return Eave { run: 0.0, len: 0.0, drop: 0.0, z: a[1], slope: 0.0 };
        }
        let slope = dz / (b[0] - a[0]);
        let drop = if sgn < 0.0 { ev * slope } else { -ev * slope };
        Eave { run: ev, len: ev.hypot(drop), drop, z: a[1] - drop, slope }
    };
    let n = pts.len();
    let eaves = [end(pts[0], pts[1], -1.0), end(pts[n - 1], pts[n - 2], 1.0)];
    let cx = if dir == "x" { (r.y0 + r.y1) / 2.0 } else { (r.x0 + r.x1) / 2.0 };
    Ok(ProfileRoof {
        rise,
        span,
        length,
        along: dir,
        arc_length,
        area: arc_length * length,
        facets: n - 1,
        facet_area: arc_length * length,
        thickness: o.thickness,
        section: pts.clone(),
        eaves,
        eave: js::max(eaves[0].len, eaves[1].len),
        eave_run: js::max(eaves[0].run, eaves[1].run),
        eave_drop: js::max(eaves[0].drop, eaves[1].drop),
        z_edge: js::min(pts[0][1], pts[n - 1][1]),
        rect: r,
        cx,
    })
}

/// `mansardProfile`'s result: the two runs, the top, the two slope lengths; `z(d)` is a method (d = inset from the eave).
#[derive(Clone, Copy, Debug)]
pub struct Mansard {
    pub run1: f64,
    pub run2: f64,
    pub top: f64,
    pub lower_slope: f64,
    pub upper_slope: f64,
    lower: f64,
    upper: f64,
    break_height: f64,
}
impl Mansard {
    pub fn z(&self, d: f64) -> f64 {
        if d <= 0.0 {
            0.0
        } else if d <= self.run1 {
            d * (self.lower * D2R).tan()
        } else {
            js::min(self.top, self.break_height + (d - self.run1) * (self.upper * D2R).tan())
        }
    }
}
/// `mansardProfile({ lower, upper, breakHeight, half })`: two slopes a side; `half` = the horizontal distance from the eave to the
/// ridge line (half the span)
pub fn mansard_profile(lower: f64, upper: f64, break_height: f64, half: f64) -> Result<Mansard, &'static str> {
    if !(lower > 1.0 && lower < 89.5) || !(upper > 1.0 && upper < 89.5) {
        return Err("model.err.pitch");
    }
    if !(upper < lower) {
        return Err("res.err.mansardpitch");
    }
    let run1 = break_height / (lower * D2R).tan();
    if !(break_height > 0.0) || !(run1 < half) {
        return Err("res.err.mansardbreak");
    }
    let run2 = half - run1;
    let top = break_height + run2 * (upper * D2R).tan();
    Ok(Mansard {
        run1,
        run2,
        top,
        lower_slope: break_height / (lower * D2R).sin(),
        upper_slope: run2 / (upper * D2R).cos(),
        lower,
        upper,
        break_height,
    })
}

/// `glazedPanes`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panes {
    pub cols: usize,
    pub rows: usize,
    pub count: usize,
    pub pane_w: f64,
    pub pane_h: f64,
    pub area: f64,
    pub bar_area: f64,
}
/// `glazedPanes({ length, width, alongSpacing, alongCount, acrossSpacing, acrossCount, barWidth })`: bars along the length (cols) and
/// across the width (rows), by spacing (centre to centre) or by count of panes. NaN = not given.
pub fn glazed_panes(
    length: f64,
    width: f64,
    along_spacing: f64,
    along_count: f64,
    across_spacing: f64,
    across_count: f64,
    bar_width: f64,
) -> Result<Panes, &'static str> {
    if !(length > 0.0 && width > 0.0) || !(bar_width >= 0.0) {
        return Err("res.err.glazed");
    }
    let split = |total: f64, spacing: f64, count: f64| -> Option<(usize, f64)> {
        let n = if count > 0.0 {
            js::round(count)
        } else if spacing > 0.0 {
            js::max(1.0, (total / spacing - 1e-9).ceil())
        } else {
            0.0
        };
        if n == 0.0 {
            return None;
        }
        let w = (total - (n - 1.0) * bar_width) / n;
        if w > 0.0 { Some((n as usize, w)) } else { None }
    };
    let (Some(a), Some(c)) = (split(length, along_spacing, along_count), split(width, across_spacing, across_count)) else {
        return Err("res.err.glazed");
    };
    let count = a.0 * c.0;
    let area = count as f64 * a.1 * c.1;
    Ok(Panes { cols: a.0, rows: c.0, count, pane_w: a.1, pane_h: c.1, area, bar_area: length * width - area })
}

/// The edges a glazing covers: all of them, or these outline edge indexes.
#[derive(Clone, Debug, PartialEq)]
pub enum GlazeEdges {
    All,
    List(Vec<i64>),
}
/// The glazing setting of a pitched roof (CadCraft_Roof.Glazing): lengths in mm, spacing centre to centre.
#[derive(Clone, Debug, PartialEq)]
pub struct Glazing {
    pub edges: GlazeEdges,
    pub along: f64,
    pub across: f64,
    pub bar_w: f64,
    pub bar_d: f64,
}
impl Glazing {
    pub fn to_json(&self) -> J {
        serde_json::json!({
            "edges": match &self.edges { GlazeEdges::All => J::String("all".into()), GlazeEdges::List(l) => serde_json::json!(l) },
            "along": crate::jsv::jnum(self.along), "across": crate::jsv::jnum(self.across), "barW": crate::jsv::jnum(self.bar_w), "barD": crate::jsv::jnum(self.bar_d),
        })
    }
}
/// `cleanGlazing(raw)`: the setting from a stored JSON text or object; `None` = none (`on: false`, no edges, or not an object)
pub fn clean_glazing(raw: &J) -> Option<Glazing> {
    let parsed: J;
    let s: &J = match raw {
        J::String(t) => {
            parsed = serde_json::from_str(t).ok()?;
            &parsed
        }
        other => other,
    };
    if !(s.is_object() || s.is_array()) || get(s, "on") == Some(&J::Bool(false)) {
        return None;
    }
    let numv = |k: &str, lo: f64, hi: f64, d: f64| -> f64 {
        let v = get(s, k);
        let x = num(v);
        let blank = matches!(v, Some(J::Null)) || matches!(v, Some(J::String(t)) if t.is_empty());
        if x.is_finite() && !blank && x >= lo && x <= hi { x } else { d }
    };
    let edges = match get(s, "edges") {
        Some(J::Array(a)) => {
            let mut out: Vec<i64> = Vec::new();
            for x in a {
                let n = num(Some(x));
                if n.is_finite() && n == n.trunc() && (0.0..1000.0).contains(&n) && !out.contains(&(n as i64)) {
                    out.push(n as i64);
                }
            }
            if out.is_empty() {
                return None;
            }
            GlazeEdges::List(out)
        }
        _ => GlazeEdges::All,
    };
    Some(Glazing {
        edges,
        along: numv("along", 200.0, 5000.0, 600.0),
        across: numv("across", 200.0, 5000.0, 600.0),
        bar_w: numv("barW", 10.0, 200.0, 50.0),
        bar_d: numv("barD", 20.0, 300.0, 80.0),
    })
}
/// `glazingText(g)`: `JSON.stringify([edges, along, across, barW, barD])`, or '' for none
pub fn glazing_text(g: Option<&Glazing>) -> String {
    match g {
        None => String::new(),
        Some(g) => {
            let edges = match &g.edges {
                GlazeEdges::All => "\"all\"".to_string(),
                GlazeEdges::List(l) => format!("[{}]", l.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",")),
            };
            format!("[{edges},{},{},{},{}]", js::num_str(g.along), js::num_str(g.across), js::num_str(g.bar_w), js::num_str(g.bar_d))
        }
    }
}

/// Sutherland–Hodgman against an axis-aligned rectangle
fn clip_rect(poly: &[V2], x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<V2> {
    fn cut(pts: &[V2], inside: &dyn Fn(V2) -> bool, hit: &dyn Fn(V2, V2) -> V2) -> Vec<V2> {
        let mut out = Vec::new();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (ia, ib) = (inside(a), inside(b));
            if ia {
                out.push(a);
            }
            if ia != ib {
                out.push(hit(a, b));
            }
        }
        out
    }
    let at = |a: V2, b: V2, k: usize, v: f64| -> V2 {
        let t = (v - a[k]) / (b[k] - a[k]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    let mut p = poly.to_vec();
    p = cut(&p, &|q| q[0] >= x0, &|a, b| at(a, b, 0, x0));
    if p.len() < 3 {
        return vec![];
    }
    p = cut(&p, &|q| q[0] <= x1, &|a, b| at(a, b, 0, x1));
    if p.len() < 3 {
        return vec![];
    }
    p = cut(&p, &|q| q[1] >= y0, &|a, b| at(a, b, 1, y0));
    if p.len() < 3 {
        return vec![];
    }
    p = cut(&p, &|q| q[1] <= y1, &|a, b| at(a, b, 1, y1));
    if p.len() < 3 { vec![] } else { p }
}
fn area2(p: &[V2]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (q, r) = (p[i], p[(i + 1) % p.len()]);
        a += q[0] * r[1] - q[1] * r[0];
    }
    (a / 2.0).abs()
}
/// Panes and bars over one roof plane (`glazePlane`'s result).
#[derive(Clone, Debug)]
pub struct Glazed {
    pub panes: Vec<Vec<V2>>,
    pub bars: Vec<Vec<V2>>,
    pub cols: usize,
    pub rows: usize,
    pub pane_w: f64,
    pub pane_h: f64,
    pub pane_area: f64,
    pub bar_area: f64,
}
/// `glazePlane(prof, { along, across, barW })`: `prof` = the plane's outline in (along the eave, up the slope) millimetres. A grid of
/// panes (spacing as `glazed_panes`) over the outline's bounding box, each cut to the outline; bars are the gaps between.
pub fn glaze_plane(prof: &[V2], along: f64, across: f64, bar_w: f64) -> Result<Glazed, &'static str> {
    let x0 = min_of(prof.iter().map(|p| p[0]));
    let x1 = max_of(prof.iter().map(|p| p[0]));
    let y0 = min_of(prof.iter().map(|p| p[1]));
    let y1 = max_of(prof.iter().map(|p| p[1]));
    let g = glazed_panes(x1 - x0, y1 - y0, along, f64::NAN, across, f64::NAN, bar_w)?;
    if g.count > 400 {
        return Err("res.err.glazedmany");
    }
    let (mut panes, mut bars): (Vec<Vec<V2>>, Vec<Vec<V2>>) = (Vec::new(), Vec::new());
    for i in 0..g.cols {
        for j in 0..g.rows {
            let a = x0 + i as f64 * (g.pane_w + bar_w);
            let b = y0 + j as f64 * (g.pane_h + bar_w);
            let c = clip_rect(prof, a, b, a + g.pane_w, b + g.pane_h);
            if !c.is_empty() && area2(&c) > 2500.0 {
                panes.push(c);
            }
        }
    }
    for i in 1..g.cols {
        let a = x0 + i as f64 * (g.pane_w + bar_w) - bar_w;
        let c = clip_rect(prof, a, y0, a + bar_w, y1);
        if !c.is_empty() && area2(&c) > 100.0 {
            bars.push(c);
        }
    }
    for j in 1..g.rows {
        let b = y0 + j as f64 * (g.pane_h + bar_w) - bar_w;
        let c = clip_rect(prof, x0, b, x1, b + bar_w);
        if !c.is_empty() && area2(&c) > 100.0 {
            bars.push(c);
        }
    }
    let pane_area = panes.iter().fold(0.0, |s, p| s + area2(p));
    let bar_area = bars.iter().fold(0.0, |s, p| s + area2(p));
    Ok(Glazed { panes, bars, cols: g.cols, rows: g.rows, pane_w: g.pane_w, pane_h: g.pane_h, pane_area, bar_area })
}
/// whether a JSON setting reads as a glazing at all (the caller's `truthy(cleanGlazing(x))`)
pub fn has_glazing(raw: &J) -> bool {
    truthy(Some(raw)) && clean_glazing(raw).is_some()
}
