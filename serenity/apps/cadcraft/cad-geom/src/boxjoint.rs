//! boxjoint.js (CadCraft 0.14.0, MW.241): the flat panels of a finger-jointed box. Pure functions: numbers in, closed
//! rectilinear outlines out. Ported function for function; BOXJOINT (`cc-engine/src/cmd/boxjoint.rs`) draws them.
//!
//! Model. The box has outer sizes W (left to right), D (front to back), H (bottom to top) and walls t thick. Along
//! each of its edges, between the t × t corner squares, the t × t strip both panels could use is cut into an odd
//! number n of equal fingers that belong to the two panels in turn. Who has the first and last finger:
//!
//! - bottom and lid: all four of their edges, and the eight corner cubes (so three panels never claim one corner);
//! - front and back: the four upright edges;
//!
//! so left and right have the second finger of every edge they touch. An open-top box has no corner cube at the top:
//! there the upright edge runs to the top and front and back take it.
//!
//! Sliding lid: left and right have a slot open at the front, the back has a slot with a bridge one thickness wide at
//! each end, the front stops under the slot, and the lid slides in over it; a rim one thickness high stays above the
//! slot.
//!
//! Kerf: every finished outline is moved outward by half the kerf (a hole inward), so the parts come out of the cut to
//! size. Fit: each boundary between a finger and a gap moves by half the fit value into the finger: slots that much
//! wider, fingers that much narrower. The fit values and the lid's play are CadCraft's own starting values.
//! All lengths are in one unit; `mm` (millimeters per unit) only converts the fit values and the lid play.
//!
//! Bound (the port's; the reference has none): an edge is cut into at most [`MAX_FINGERS`] fingers. A finger so
//! narrow that an edge would take more is refused before anything is built ([`Refusal::TooManyFingers`]), where the
//! reference would build an outline of any length.

use cc_cad::js;

/// The most fingers along one edge this port builds.
pub const MAX_FINGERS: f64 = 2001.0;
/// mm: how much higher the slot is than the lid is thick, and the lid narrower than the box (`LID_PLAY`).
pub const LID_PLAY: f64 = 0.2;

/// The kind of box (`KINDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Closed,
    Open,
    Sliding,
}

impl Kind {
    /// The reference's word (the words a person sees are `boxjoint.kind.<key>`).
    pub fn key(self) -> &'static str {
        match self {
            Kind::Closed => "closed",
            Kind::Open => "open",
            Kind::Sliding => "sliding",
        }
    }
    pub fn from_key(k: &str) -> Option<Kind> {
        [Kind::Closed, Kind::Open, Kind::Sliding].into_iter().find(|x| x.key() == k)
    }
}

/// The fit of the joints (`FITS`): mm added to each slot width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Loose,
    Snug,
    Tight,
}

impl Fit {
    pub fn key(self) -> &'static str {
        match self {
            Fit::Loose => "loose",
            Fit::Snug => "snug",
            Fit::Tight => "tight",
        }
    }
    pub fn from_key(k: &str) -> Option<Fit> {
        [Fit::Loose, Fit::Snug, Fit::Tight].into_iter().find(|x| x.key() == k)
    }
    /// mm added to each slot width.
    pub fn mm(self) -> f64 {
        match self {
            Fit::Loose => 0.1,
            Fit::Snug => 0.0,
            Fit::Tight => -0.05,
        }
    }
}

/// A box's recipe. `inside` = the three sizes are the inside ones (`measure: 'inside'`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub inside: bool,
    pub thickness: f64,
    pub finger: f64,
    pub kerf: f64,
    pub fit: Fit,
    pub kind: Kind,
}

/// `defaultSpec(mm)`.
pub fn default_spec(mm: f64) -> Spec {
    Spec {
        width: 100.0 / mm,
        depth: 60.0 / mm,
        height: 40.0 / mm,
        inside: false,
        thickness: 3.0 / mm,
        finger: 8.0 / mm,
        kerf: 0.0,
        fit: Fit::Snug,
        kind: Kind::Closed,
    }
}

/// The odd whole number nearest to x, at least 3 (`nearestOdd`).
pub fn nearest_odd(x: f64) -> f64 {
    js::max(3.0, 2.0 * js::round((x - 1.0) / 2.0) + 1.0)
}

/// Outer sizes (W, D, H) from the typed ones (`outerSize`).
pub fn outer_size(s: &Spec, mm: f64) -> (f64, f64, f64) {
    let (t, g) = (s.thickness, LID_PLAY / mm);
    if !s.inside {
        return (s.width, s.depth, s.height);
    }
    let extra = match s.kind {
        Kind::Open => t,
        Kind::Sliding => 3.0 * t + g,
        Kind::Closed => 2.0 * t,
    };
    (s.width + 2.0 * t, s.depth + 2.0 * t, s.height + extra)
}

/// One run of a panel's side: up to `to` along the side, the outline lies `d` inside the side's outer line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    to: f64,
    d: f64,
}

/// The finger runs of one edge over [a, b]; `first` = this panel has the first (and so the last) finger. `n` is a
/// whole number the caller has already bounded.
fn fingers(a: f64, b: f64, n: f64, first: bool, t: f64, delta: f64) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut i = 0.0;
    while i < n {
        let mine = ((i % 2.0) == 0.0) == first;
        // a boundary between two fingers moves into the finger that is this panel's
        let to = if i == n - 1.0 { b } else { a + ((b - a) * (i + 1.0)) / n + if mine { -delta / 2.0 } else { delta / 2.0 } };
        runs.push(Run { to, d: if mine { 0.0 } else { t } });
        i += 1.0;
    }
    runs
}

/// An edge between two corners of a side of length `len`.
fn edge(len: f64, t: f64, n: f64, first: bool, delta: f64) -> Vec<Run> {
    let mut r = fingers(t, len - t, n, first, t, delta);
    if let Some(last) = r.last_mut() {
        last.to = len;
    }
    r
}

fn straight(len: f64) -> Vec<Run> {
    vec![Run { to: len, d: 0.0 }]
}

/// A point of an outline.
pub type Pt = [f64; 2];

/// The outline (anticlockwise, from the lower left) of a U × V panel from its four sides, each given in the direction
/// of travel.
fn outline(u: f64, v: f64, sides: &[Vec<Run>; 4]) -> Vec<Pt> {
    let lens = [u, v, u, v];
    let at = |i: usize, s: f64, d: f64| -> Pt {
        match i {
            0 => [s, d],
            1 => [u - d, s],
            2 => [u - s, v - d],
            _ => [d, v - s],
        }
    };
    let mut pts: Vec<Pt> = Vec::new();
    for (i, (runs, len)) in sides.iter().zip(lens).enumerate() {
        let (Some(prev), Some(next)) = (sides.get((i + 3) % 4), sides.get((i + 1) % 4)) else { continue };
        let (Some(prev_last), Some(first), Some(next_first)) = (prev.last(), runs.first(), next.first()) else { continue };
        // the corner points: as far along as the neighbouring side lies inside, as deep as this side does there
        let mut d = first.d;
        pts.push(at(i, prev_last.d, d));
        for (before, run) in runs.iter().zip(runs.iter().skip(1)) {
            if run.d == d {
                continue;
            }
            let s = before.to;
            pts.push(at(i, s, d));
            d = run.d;
            pts.push(at(i, s, d));
        }
        pts.push(at(i, len - next_first.d, d));
    }
    tidy(&pts, 1e-9)
}

/// Without repeated points and points in the middle of a straight run (`tidy`).
pub fn tidy(pts: &[Pt], eps: f64) -> Vec<Pt> {
    let same = |a: &Pt, b: &Pt| (a[0] - b[0]).abs() <= eps && (a[1] - b[1]).abs() <= eps;
    let around = |list: &[Pt], i: usize| -> Option<(Pt, Pt)> {
        let n = list.len();
        if n == 0 {
            return None;
        }
        Some((*list.get((i + n - 1) % n)?, *list.get((i + 1) % n)?))
    };
    let p: Vec<Pt> = pts.iter().enumerate().filter(|(i, q)| around(pts, *i).is_none_or(|(a, _)| !same(q, &a))).map(|(_, q)| *q).collect();
    p.iter()
        .enumerate()
        .filter(|(i, q)| {
            let Some((a, b)) = around(&p, *i) else { return true };
            !(((a[0] - q[0]).abs() <= eps && (q[0] - b[0]).abs() <= eps) || ((a[1] - q[1]).abs() <= eps && (q[1] - b[1]).abs() <= eps))
        })
        .map(|(_, q)| *q)
        .collect()
}

/// `signedArea(p)`: above zero for an anticlockwise loop.
pub fn signed_area(p: &[Pt]) -> f64 {
    let n = p.len();
    let mut s = 0.0;
    for (i, a) in p.iter().enumerate() {
        let Some(b) = p.get((i + 1) % n.max(1)) else { continue };
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// A rectilinear loop moved `h` to the right of its direction of travel (outward for an anticlockwise one):
/// `offsetLoop`.
pub fn offset_loop(p: &[Pt], h: f64) -> Vec<Pt> {
    if h == 0.0 || h.is_nan() {
        return p.to_vec();
    }
    let n = p.len();
    let unit = |a: &Pt, b: &Pt| [js::sign(b[0] - a[0]), js::sign(b[1] - a[1])];
    p.iter()
        .enumerate()
        .map(|(i, q)| {
            let (Some(a), Some(b)) = (p.get((i + n - 1) % n), p.get((i + 1) % n)) else { return *q };
            let (u, v) = (unit(a, q), unit(q, b));
            [q[0] + h * (u[1] + v[1]), q[1] - h * (u[0] + v[0])]
        })
        .collect()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Pt> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Which of a box's three sizes a refusal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Width,
    Depth,
    Height,
}

impl Axis {
    /// The reference's word (the words a person sees are `boxjoint.axis.<key>`).
    pub fn key(self) -> &'static str {
        match self {
            Axis::Width => "width",
            Axis::Depth => "depth",
            Axis::Height => "height",
        }
    }
}

/// Why a recipe is refused (`{ ok: false, error, … }`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// a size, the thickness or the finger is not a number above zero, or the kerf is below zero
    Number,
    /// the finger is narrower than the kerf
    FingerKerf,
    /// the finger is narrower than half the thickness (`min`)
    FingerThin { min: f64 },
    /// the material is thicker than a quarter of the smallest side (`side`); `max` is that quarter
    Thick { max: f64, side: f64 },
    /// a side is too short for three fingers; `max` is the widest finger that fits
    SideShort { axis: Axis, span: f64, max: f64 },
    /// the box is too narrow for a sliding lid
    LidNarrow,
    /// the port's bound: an edge would take more than [`MAX_FINGERS`] fingers
    TooManyFingers,
}

impl Refusal {
    /// The reference's code (the words are `boxjoint.err.<code>`). The port's own bound has no words in the catalog:
    /// it reads as the reference's refusal of sizes that make no box.
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::Number | Refusal::TooManyFingers => "number",
            Refusal::FingerKerf => "finger-kerf",
            Refusal::FingerThin { .. } => "finger-thin",
            Refusal::Thick { .. } => "thick",
            Refusal::SideShort { .. } => "side-short",
            Refusal::LidNarrow => "lid-narrow",
        }
    }
}

/// Why a recipe is refused, or None (`refusal`).
fn refusal(s: &Spec, w: f64, d: f64, h: f64, g: f64) -> Option<Refusal> {
    let (t, f, k) = (s.thickness, s.finger, s.kerf);
    if ![s.width, s.depth, s.height, t, f].into_iter().all(|v| v.is_finite() && v > 0.0) || !(k.is_finite() && k >= 0.0) {
        return Some(Refusal::Number);
    }
    if f < k {
        return Some(Refusal::FingerKerf);
    }
    if f < t / 2.0 {
        return Some(Refusal::FingerThin { min: t / 2.0 });
    }
    let small = js::min(js::min(w, d), h);
    if t > small / 4.0 + 1e-9 {
        return Some(Refusal::Thick { max: small / 4.0, side: small });
    }
    let up = match s.kind {
        Kind::Open => h - t,
        Kind::Sliding => h - 4.0 * t - g,
        Kind::Closed => h - 2.0 * t,
    };
    for (axis, span) in [(Axis::Width, w - 2.0 * t), (Axis::Depth, d - 2.0 * t), (Axis::Height, up)] {
        if span < 3.0 * f - 1e-9 {
            return Some(Refusal::SideShort { axis, span, max: span / 3.0 });
        }
    }
    if s.kind == Kind::Sliding && w - 4.0 * t - g < t {
        return Some(Refusal::LidNarrow);
    }
    None
}

/// The fingers of one edge as fitted: how many, and how wide each is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fingers {
    pub n: f64,
    pub f: f64,
}

/// One panel: its name (`bottom`, `top`, `front`, `back`, `left`, `right`, `lid`), its outline (anticlockwise, its
/// lower left at 0, 0), its holes, and its size.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub id: &'static str,
    pub outline: Vec<Pt>,
    pub holes: Vec<Vec<Pt>>,
    pub w: f64,
    pub h: f64,
}

/// The panels of a box, its outer sizes and its fitted fingers.
#[derive(Clone, Debug, PartialEq)]
pub struct Panels {
    pub panels: Vec<Panel>,
    /// (W, D, H)
    pub outer: (f64, f64, f64),
    pub width: Fingers,
    pub depth: Fingers,
    pub height: Fingers,
    /// a sliding-lid box: the front corners' fingers (they stop under the slot)
    pub height_front: Option<Fingers>,
}

/// The panels of a box (`boxPanels`), or why the recipe is refused.
pub fn box_panels(s: &Spec, mm: f64) -> Result<Panels, Refusal> {
    let (w, d, h) = outer_size(s, mm);
    let g = LID_PLAY / mm;
    if let Some(bad) = refusal(s, w, d, h, g) {
        return Err(bad);
    }
    let (t, finger, kerf, kind) = (s.thickness, s.finger, s.kerf, s.kind);
    let delta = s.fit.mm() / mm;
    let fit = |span: f64| {
        let n = nearest_odd(span / finger);
        Fingers { n, f: span / n }
    };
    // sliding lid: the slot's lower and upper edge
    let (zs0, zs1) = (h - 2.0 * t - g, h - t);
    let (open, sliding) = (kind == Kind::Open, kind == Kind::Sliding);
    let (nx, ny) = (fit(w - 2.0 * t), fit(d - 2.0 * t));
    let nz = fit(if open {
        h - t
    } else if sliding {
        zs0 - 2.0 * t
    } else {
        h - 2.0 * t
    });
    let nz_front = if sliding { fit(zs0 - t) } else { nz };
    if ![nx, ny, nz, nz_front].into_iter().all(|x| x.n.is_finite() && x.n <= MAX_FINGERS) {
        return Err(Refusal::TooManyFingers);
    }

    // bottom and lid have the first finger, so a wall does not
    let flat = |len: f64, n: f64| edge(len, t, n, true, delta);
    let rail = |len: f64, n: f64| edge(len, t, n, false, delta);
    // an upright side of a wall from z = 0 up to `top`, listed going up; `mine` = front or back
    let upright = |top: f64, mine: bool| if open { fingers(t, h, nz.n, mine, t, delta) } else { edge(top, t, nz.n, mine, delta) };
    let down = |runs: &[Run], len: f64| -> Vec<Run> {
        let mut out: Vec<Run> = Vec::with_capacity(runs.len());
        let mut before = 0.0;
        for r in runs {
            out.push(Run { to: len - before, d: r.d });
            before = r.to;
        }
        out.reverse();
        out
    };

    // a panel before the kerf: its name, its outline and its holes
    type Raw = (&'static str, Vec<Pt>, Vec<Vec<Pt>>);
    let mut panels: Vec<Raw> = Vec::new();
    let plate = || outline(w, d, &[flat(w, nx.n), flat(d, ny.n), flat(w, nx.n), flat(d, ny.n)]);
    // a wall that is not part of a sliding-lid box: front / back (mine) or left / right
    let wall = |len: f64, n: f64, mine: bool| {
        let up = upright(h, mine);
        let back = down(&up, h);
        outline(len, h, &[rail(len, n), up, if open { straight(len) } else { rail(len, n) }, back])
    };
    panels.push(("bottom", plate(), Vec::new()));
    if kind == Kind::Closed {
        panels.push(("top", plate(), Vec::new()));
    }
    if !sliding {
        panels.push(("front", wall(w, nx.n, true), Vec::new()));
        panels.push(("back", wall(w, nx.n, true), Vec::new()));
        panels.push(("left", wall(d, ny.n, false), Vec::new()));
        panels.push(("right", wall(d, ny.n, false), Vec::new()));
    } else {
        // the front stops under the slot
        let front = fingers(t, zs0, nz_front.n, true, t, delta);
        let front_down = down(&front, zs0);
        panels.push(("front", outline(w, zs0, &[rail(w, nx.n), front, straight(w), front_down]), Vec::new()));
        // the back: fingers up to one thickness under the slot, above that the upright edge is the side panel's
        let mut back_up = fingers(t, zs0 - t, nz.n, true, t, delta);
        if let Some(last) = back_up.last_mut() {
            last.to -= delta / 2.0;
        }
        back_up.push(Run { to: h, d: t });
        let back_down = down(&back_up, h);
        panels.push(("back", outline(w, h, &[rail(w, nx.n), back_up, straight(w), back_down]), vec![rect(2.0 * t, zs0, w - 2.0 * t, zs1)]));
        // left and right: the front edge has the slot, the back edge is whole from one thickness under it
        for id in ["left", "right"] {
            let mut rear = fingers(t, zs0 - t, nz.n, false, t, delta);
            if let Some(last) = rear.last_mut() {
                last.to += delta / 2.0;
            }
            rear.push(Run { to: h, d: 0.0 });
            let mut fore = fingers(t, zs0, nz_front.n, false, t, delta);
            fore.push(Run { to: zs1, d: d - t });
            fore.push(Run { to: h, d: 0.0 });
            let fore_down = down(&fore, h);
            panels.push((id, outline(d, h, &[rail(d, ny.n), rear, straight(d), fore_down]), Vec::new()));
        }
        let (x0, x1, a, b) = (g / 2.0, w - g / 2.0, 2.0 * t + g / 2.0, w - 2.0 * t - g / 2.0);
        panels.push(("lid", vec![[x0, 0.0], [x1, 0.0], [x1, d - t], [b, d - t], [b, d], [a, d], [a, d - t], [x0, d - t]], Vec::new()));
    }

    let out = panels
        .into_iter()
        .map(|(id, lp, holes)| {
            let o = offset_loop(&lp, kerf / 2.0);
            let (min_x, min_y) = (js::min_of(o.iter().map(|q| q[0])), js::min_of(o.iter().map(|q| q[1])));
            let home = |p: &[Pt]| -> Vec<Pt> { p.iter().map(|q| [q[0] - min_x, q[1] - min_y]).collect() };
            let at0 = home(&o);
            let (pw, ph) = (js::max_of(at0.iter().map(|q| q[0])), js::max_of(at0.iter().map(|q| q[1])));
            Panel { id, holes: holes.iter().map(|hl| home(&offset_loop(hl, -kerf / 2.0))).collect(), outline: at0, w: pw, h: ph }
        })
        .collect();
    Ok(Panels { panels: out, outer: (w, d, h), width: nx, depth: ny, height: nz, height_front: sliding.then_some(nz_front) })
}

/// The panels side by side from the left, `gap` apart, bottoms on one line: each panel's x (`layoutRow`).
pub fn layout_row(panels: &[Panel], gap: f64) -> Vec<f64> {
    let mut x = 0.0;
    panels
        .iter()
        .map(|p| {
            let at = x;
            x += p.w + gap;
            at
        })
        .collect()
}

#[cfg(test)]
mod tests {
    //! Expected values: the reference's `boxjoint.js` run under Node (CadCraft 0.14.0). A long outline is compared by
    //! its point count, its signed area and the checksum Σ (i + 1)·(x + 2y) the same run printed; the short ones point
    //! for point.
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
    }
    fn checksum(l: &[Pt]) -> f64 {
        l.iter().enumerate().map(|(i, p)| (i as f64 + 1.0) * (p[0] + 2.0 * p[1])).sum()
    }
    fn same(got: &[Pt], want: &[Pt]) {
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, w) in got.iter().zip(want) {
            assert!(close(g[0], w[0]) && close(g[1], w[1]), "{g:?} is not {w:?} in {got:?}");
        }
    }
    /// id, w, h, points, signed area, checksum, holes
    type Row = (&'static str, f64, f64, usize, f64, f64, usize);
    fn check(r: &Panels, rows: &[Row]) {
        let ids: Vec<&str> = r.panels.iter().map(|p| p.id).collect();
        assert_eq!(ids, rows.iter().map(|r| r.0).collect::<Vec<_>>());
        for (p, row) in r.panels.iter().zip(rows) {
            assert!(close(p.w, row.1) && close(p.h, row.2), "{}: {} by {}", p.id, p.w, p.h);
            assert_eq!(p.outline.len(), row.3, "{}", p.id);
            assert!(close(signed_area(&p.outline), row.4), "{}: area {}", p.id, signed_area(&p.outline));
            assert!(close(checksum(&p.outline), row.5), "{}: checksum {}", p.id, checksum(&p.outline));
            assert_eq!(p.holes.len(), row.6, "{}", p.id);
            // every outline is rectilinear and anticlockwise, with its lower left at 0, 0
            assert!(signed_area(&p.outline) > 0.0);
            let n = p.outline.len();
            for (i, a) in p.outline.iter().enumerate() {
                let b = p.outline[(i + 1) % n];
                assert!((a[0] - b[0]).abs() < 1e-9 || (a[1] - b[1]).abs() < 1e-9, "{}: a slanted piece at {i}", p.id);
            }
            assert!(close(js::min_of(p.outline.iter().map(|q| q[0])), 0.0) && close(js::min_of(p.outline.iter().map(|q| q[1])), 0.0));
        }
    }
    fn fingers_of(r: &Panels) -> [(f64, f64); 3] {
        [(r.width.n, r.width.f), (r.depth.n, r.depth.f), (r.height.n, r.height.f)]
    }
    fn d() -> Spec {
        default_spec(1.0)
    }

    #[test]
    fn the_starting_recipe_and_the_outer_sizes() {
        let s = d();
        assert_eq!(
            (s.width, s.depth, s.height, s.inside, s.thickness, s.finger, s.kerf, s.fit, s.kind),
            (100.0, 60.0, 40.0, false, 3.0, 8.0, 0.0, Fit::Snug, Kind::Closed)
        );
        let i = default_spec(25.4);
        assert!(close(i.width, 3.937007874015748) && close(i.thickness, 0.11811023622047245) && close(i.finger, 0.31496062992125984));
        // nearestOdd of 0, 1, 2, 3.9, 4, 5.5, 6, 11.5, 12.5, -3
        assert_eq!(
            [0.0, 1.0, 2.0, 3.9, 4.0, 5.5, 6.0, 11.5, 12.5, -3.0].map(nearest_odd),
            [3.0, 3.0, 3.0, 3.0, 5.0, 5.0, 7.0, 11.0, 13.0, 3.0]
        );
        let inside = Spec { inside: true, ..d() };
        assert_eq!(outer_size(&d(), 1.0), (100.0, 60.0, 40.0));
        assert_eq!(outer_size(&inside, 1.0), (106.0, 66.0, 46.0));
        assert_eq!(outer_size(&Spec { kind: Kind::Open, ..inside }, 1.0), (106.0, 66.0, 43.0));
        assert_eq!(outer_size(&Spec { kind: Kind::Sliding, ..inside }, 1.0), (106.0, 66.0, 49.2));
        assert!(close(outer_size(&Spec { kind: Kind::Sliding, ..inside }, 25.4).2, 49.00787401574803));
        assert_eq!(
            (Kind::from_key("sliding"), Kind::from_key("x"), Fit::from_key("tight"), Fit::from_key("")),
            (Some(Kind::Sliding), None, Some(Fit::Tight), None)
        );
    }

    #[test]
    fn a_closed_box_is_six_panels_whose_fingers_take_turns() {
        let r = box_panels(&d(), 1.0).expect("a box");
        assert_eq!(r.outer, (100.0, 60.0, 40.0));
        let f = fingers_of(&r);
        assert!(
            f[0].0 == 11.0 && close(f[0].1, 8.545454545454545) && f[1].0 == 7.0 && close(f[1].1, 7.714285714285714) && f[2] == (5.0, 6.8),
            "{f:?}"
        );
        assert_eq!(r.height_front, None);
        check(
            &r,
            &[
                ("bottom", 100.0, 60.0, 68, 5604.779220779214, 273631.99999999994, 0),
                ("top", 100.0, 60.0, 68, 5604.779220779214, 273631.99999999994, 0),
                ("front", 100.0, 40.0, 60, 3574.763636363634, 172260.0, 0),
                ("back", 100.0, 40.0, 60, 3574.763636363634, 172260.0, 0),
                ("left", 60.0, 40.0, 44, 2056.4571428571444, 72864.0, 0),
                ("right", 60.0, 40.0, 44, 2056.4571428571444, 72864.0, 0),
            ],
        );
        // the left wall, point for point: it has the second finger of every edge it touches
        same(
            &r.panels[4].outline,
            &[
                [10.714285714285715, 3.0],
                [10.714285714285715, 0.0],
                [18.42857142857143, 0.0],
                [18.42857142857143, 3.0],
                [26.142857142857142, 3.0],
                [26.142857142857142, 0.0],
                [33.85714285714286, 0.0],
                [33.85714285714286, 3.0],
                [41.57142857142857, 3.0],
                [41.57142857142857, 0.0],
                [49.285714285714285, 0.0],
                [49.285714285714285, 3.0],
                [57.0, 3.0],
                [57.0, 9.8],
                [60.0, 9.8],
                [60.0, 16.6],
                [57.0, 16.6],
                [57.0, 23.4],
                [60.0, 23.4],
                [60.0, 30.2],
                [57.0, 30.2],
                [57.0, 37.0],
                [49.285714285714285, 37.0],
                [49.285714285714285, 40.0],
                [41.57142857142857, 40.0],
                [41.57142857142857, 37.0],
                [33.85714285714286, 37.0],
                [33.85714285714286, 40.0],
                [26.14285714285714, 40.0],
                [26.14285714285714, 37.0],
                [18.42857142857143, 37.0],
                [18.42857142857143, 40.0],
                [10.714285714285715, 40.0],
                [10.714285714285715, 37.0],
                [3.0, 37.0],
                [3.0, 30.2],
                [0.0, 30.2],
                [0.0, 23.4],
                [3.0, 23.4],
                [3.0, 16.6],
                [0.0, 16.6],
                [0.0, 9.8],
                [3.0, 9.8],
                [3.0, 3.0],
            ],
        );
        // the front wall's first and last points
        same(
            &r.panels[2].outline[..4],
            &[[11.545454545454545, 3.0], [11.545454545454545, 0.0], [20.09090909090909, 0.0], [20.09090909090909, 3.0]],
        );
        same(&r.panels[2].outline[58..], &[[0.0, 9.8], [0.0, 3.0]]);
        assert_eq!(layout_row(&r.panels, 6.0), [0.0, 106.0, 212.0, 318.0, 424.0, 490.0]);
    }

    #[test]
    fn an_open_box_has_no_top_and_its_upright_edges_run_to_the_top() {
        let r = box_panels(&Spec { kind: Kind::Open, ..d() }, 1.0).expect("a box");
        assert_eq!(fingers_of(&r)[2], (5.0, 7.4));
        check(
            &r,
            &[
                ("bottom", 100.0, 60.0, 68, 5604.779220779214, 273631.99999999994, 0),
                ("front", 100.0, 40.0, 40, 3739.3818181818187, 65800.0, 0),
                ("back", 100.0, 40.0, 40, 3739.3818181818187, 65800.0, 0),
                ("left", 60.0, 40.0, 32, 2156.2285714285713, 33144.0, 0),
                ("right", 60.0, 40.0, 32, 2156.2285714285713, 33144.0, 0),
            ],
        );
    }

    #[test]
    fn a_sliding_lid_box_has_a_slot_a_short_front_and_a_lid() {
        let r = box_panels(&Spec { kind: Kind::Sliding, ..d() }, 1.0).expect("a box");
        assert!(r.height.n == 3.0 && close(r.height.f, 9.266666666666666));
        let front = r.height_front.expect("the front corners");
        assert!(front.n == 3.0 && close(front.f, 10.266666666666666));
        check(
            &r,
            &[
                ("bottom", 100.0, 60.0, 68, 5604.779220779214, 273631.99999999994, 0),
                ("front", 100.0, 33.8, 32, 3146.5818181818167, 39788.4, 0),
                ("back", 100.0, 40.0, 36, 3717.381818181817, 53252.79999999999, 1),
                ("left", 60.0, 40.0, 30, 1989.828571428571, 32456.200000000004, 0),
                ("right", 60.0, 40.0, 30, 1989.828571428571, 32456.200000000004, 0),
                ("lid", 99.80000000000001, 60.0, 8, 5952.000000000002, 5249.200000000001, 0),
            ],
        );
        same(&r.panels[2].holes[0], &[[6.0, 33.8], [94.0, 33.8], [94.0, 37.0], [6.0, 37.0]]);
        same(
            &r.panels[5].outline,
            &[
                [0.0, 0.0],
                [99.80000000000001, 0.0],
                [99.80000000000001, 57.0],
                [93.80000000000001, 57.0],
                [93.80000000000001, 60.0],
                [6.0, 60.0],
                [6.0, 57.0],
                [0.0, 57.0],
            ],
        );
        // the left wall: fingers up the back edge, the rim, the slot open at the front, fingers down the front edge
        same(
            &r.panels[3].outline[12..],
            &[
                [57.0, 3.0],
                [57.0, 12.266666666666666],
                [60.0, 12.266666666666666],
                [60.0, 21.53333333333333],
                [57.0, 21.53333333333333],
                [57.0, 30.799999999999997],
                [60.0, 30.799999999999997],
                [60.0, 40.0],
                [0.0, 40.0],
                [0.0, 37.0],
                [57.0, 37.0],
                [57.0, 33.8],
                [3.0, 33.8],
                [3.0, 23.53333333333333],
                [0.0, 23.53333333333333],
                [0.0, 13.266666666666666],
                [3.0, 13.266666666666666],
                [3.0, 3.0],
            ],
        );
    }

    #[test]
    fn the_kerf_grows_the_outlines_and_the_fit_moves_the_finger_sides() {
        let r = box_panels(&Spec { kerf: 0.2, fit: Fit::Loose, ..d() }, 1.0).expect("a box");
        check(
            &r,
            &[
                ("bottom", 100.19999999999999, 60.2, 68, 5641.619220779223, 274424.19999999995, 0),
                ("top", 100.19999999999999, 60.2, 68, 5641.619220779223, 274424.19999999995, 0),
                ("front", 100.19999999999999, 40.2, 60, 3605.803636363636, 172899.00000000003, 0),
                ("back", 100.19999999999999, 40.2, 60, 3605.803636363636, 172899.00000000003, 0),
                ("left", 60.2, 40.2, 44, 2077.0971428571415, 73191.80000000002, 0),
                ("right", 60.2, 40.2, 44, 2077.0971428571415, 73191.80000000002, 0),
            ],
        );
        // inside sizes, a tight fit and a kerf on a sliding-lid box: the hole shrinks by the kerf
        let s = box_panels(&Spec { kind: Kind::Sliding, kerf: 0.15, fit: Fit::Tight, inside: true, ..d() }, 1.0).expect("a box");
        assert_eq!(s.outer, (106.0, 66.0, 49.2));
        assert!(s.width.n == 13.0 && close(s.width.f, 7.6923076923076925) && s.height.n == 5.0 && close(s.height.f, 7.4));
        assert_eq!(s.height_front.map(|f| f.n), Some(5.0));
        check(
            &s,
            &[
                ("bottom", 106.15, 66.15, 76, 6601.413708791208, 378893.25000000006, 0),
                ("front", 106.15, 43.150000000000006, 44, 4310.38403846154, 84502.65, 0),
                ("back", 106.15, 49.35000000000001, 48, 4920.664038461539, 104829.59999999999, 1),
                ("left", 66.15, 49.35000000000001, 38, 2816.2703571428574, 58794.9, 0),
                ("right", 66.15, 49.35000000000001, 38, 2816.2703571428574, 58794.9, 0),
                ("lid", 105.95, 66.15, 8, 6972.592500000002, 5741.200000000001, 0),
            ],
        );
        same(&s.panels[2].holes[0], &[[6.15, 43.150000000000006], [100.0, 43.150000000000006], [100.0, 46.2], [6.15, 46.2]]);
        // a box in inches: the fit values and the lid's play are converted from millimeters
        let inch =
            Spec { width: 4.0, depth: 2.5, height: 1.5, thickness: 0.125, finger: 0.3125, fit: Fit::Loose, kind: Kind::Sliding, ..d() };
        let i = box_panels(&inch, 25.4).expect("a box");
        check(
            &i,
            &[
                ("bottom", 4.0, 2.5, 76, 9.31737799601974, 14297.500000000002, 0),
                ("front", 4.0, 1.2421259842519685, 36, 4.587819250959015, 1964.3208661417323, 0),
                ("back", 4.0, 1.5, 40, 5.533521350696547, 2541.5964566929133, 1),
                ("left", 2.5, 1.5, 30, 3.063982236595426, 1266.6217191601052, 0),
                ("right", 2.5, 1.5, 30, 3.063982236595426, 1266.6217191601052, 0),
                ("lid", 3.9921259842519685, 2.5, 8, 9.917814960629922, 216.38976377952756, 0),
            ],
        );
    }

    #[test]
    fn a_recipe_that_makes_no_box_is_refused_with_the_references_reason() {
        let no = |s: Spec| box_panels(&s, 1.0).expect_err("refused");
        assert_eq!(no(Spec { width: 0.0, ..d() }), Refusal::Number);
        assert_eq!(no(Spec { kerf: -1.0, ..d() }), Refusal::Number);
        assert_eq!(no(Spec { finger: f64::NAN, ..d() }), Refusal::Number);
        assert_eq!(no(Spec { height: f64::INFINITY, ..d() }), Refusal::Number);
        assert_eq!(no(Spec { finger: 2.0, kerf: 2.5, ..d() }), Refusal::FingerKerf);
        assert_eq!(no(Spec { finger: 1.0, ..d() }), Refusal::FingerThin { min: 1.5 });
        assert_eq!(no(Spec { thickness: 11.0, ..d() }), Refusal::Thick { max: 10.0, side: 40.0 });
        let short = |s: Spec| match no(s) {
            Refusal::SideShort { axis, span, max } => (axis, span, max),
            other => panic!("not a short side: {other:?}"),
        };
        let (axis, span, max) = short(Spec { width: 20.0, depth: 20.0, height: 20.0, ..d() });
        assert!(axis == Axis::Width && span == 14.0 && close(max, 4.666666666666667));
        let (axis, span, max) = short(Spec { depth: 26.0, ..d() });
        assert!(axis == Axis::Depth && span == 20.0 && close(max, 6.666666666666667));
        let (axis, span, max) = short(Spec { height: 28.0, ..d() });
        assert!(axis == Axis::Height && span == 22.0 && close(max, 7.333333333333333));
        let (axis, span, max) = short(Spec { height: 26.0, kind: Kind::Open, ..d() });
        assert!(axis == Axis::Height && span == 23.0 && close(max, 7.666666666666667));
        assert_eq!(
            no(Spec { width: 30.0, depth: 30.0, height: 60.0, finger: 4.0, thickness: 6.0, kind: Kind::Sliding, ..d() }),
            Refusal::LidNarrow
        );
        let codes = [
            Refusal::Number,
            Refusal::FingerKerf,
            Refusal::FingerThin { min: 1.0 },
            Refusal::Thick { max: 1.0, side: 1.0 },
            Refusal::LidNarrow,
        ]
        .map(|r| r.code());
        assert_eq!(codes, ["number", "finger-kerf", "finger-thin", "thick", "lid-narrow"]);
        assert_eq!((Refusal::SideShort { axis: Axis::Depth, span: 1.0, max: 1.0 }.code(), Axis::Depth.key()), ("side-short", "depth"));
    }

    #[test]
    fn an_edge_of_more_fingers_than_the_port_builds_is_refused() {
        // boxPanels({ …default, width: 1e6, finger: 1.6 }) in the reference: 625,000 fingers along the width, and it
        // stops with "RangeError: Maximum call stack size exceeded". The port refuses before building anything.
        let many = Spec { width: 1e6, finger: 1.6, ..d() };
        assert_eq!(box_panels(&many, 1.0), Err(Refusal::TooManyFingers));
        assert_eq!(Refusal::TooManyFingers.code(), "number");
        // the most it builds: 2,001 fingers along the width
        let most = Spec { width: 2001.0 * 8.0 + 6.0, ..d() };
        let r = box_panels(&most, 1.0).expect("a long box");
        assert_eq!(r.width.n, MAX_FINGERS);
        assert_eq!(box_panels(&Spec { width: 2003.0 * 8.0 + 6.0, ..d() }, 1.0), Err(Refusal::TooManyFingers));
    }

    #[test]
    fn loops_are_tidied_and_moved_by_the_kerf() {
        let sq: [Pt; 4] = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(tidy(&[[0.0, 0.0], [0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 10.0], [10.0, 10.0], [0.0, 10.0]], 1e-9), sq);
        assert_eq!(offset_loop(&sq, 1.0), [[-1.0, -1.0], [11.0, -1.0], [11.0, 11.0], [-1.0, 11.0]]);
        assert_eq!(offset_loop(&sq, 0.0), sq);
        assert_eq!((signed_area(&sq), signed_area(&[[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]])), (100.0, -100.0));
        assert!(tidy(&[], 1e-9).is_empty() && offset_loop(&[], 1.0).is_empty() && signed_area(&[]) == 0.0);
    }
}
