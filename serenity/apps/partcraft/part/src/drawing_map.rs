//! drawing-map.js (0.12 ORS4.12, 0.17.0): the mapping between a placed view on a sheet and the model. View coordinates (u, v) are
//! model millimetres seen along the view's direction (u to the view's right, v up); for a model point p, u = p . basis.right and
//! v = p . basis.up. The sheet is millimetres from its lower-left corner. A broken view is piecewise linear along an axis: the part
//! between a break's `from` and `to` takes BREAK_GAP millimetres on paper.

use crate::drawing_anchors::Basis;
use crate::js;
use crate::jv;
use crate::vec::{self as v, V3};
use serde_json::Value;

type P2 = [f64; 2];

/// `BREAK_GAP`: mm on paper.
pub const BREAK_GAP: f64 = 6.0;

/// One break of a view: `axis` 'u' or 'v', the stretch `from` .. `to` is taken away.
#[derive(Clone, Debug)]
pub struct Break {
    pub axis: char,
    pub from: f64,
    pub to: f64,
}

/// The one axis of a view: paper millimetres from `start` to a model coordinate and back.
#[derive(Clone, Debug)]
pub struct AxisMap {
    start: f64,
    s: f64,
    pub breaks: Vec<Break>,
}

/// `axisMap(start, s, breaks)`.
pub fn axis_map(start: f64, s: f64, breaks: &[Break]) -> AxisMap {
    let mut bs: Vec<Break> = Vec::new();
    // filter b.to > b.from, then a stable sort by from
    for b in breaks.iter().filter(|b| b.to > b.from) {
        let mut at = bs.len();
        while at > 0 && bs[at - 1].from - b.from > 0.0 {
            at -= 1;
        }
        bs.insert(at, b.clone());
    }
    AxisMap { start, s, breaks: bs }
}
impl AxisMap {
    /// Paper millimetres from `start` to model coordinate c.
    pub fn fwd(&self, c: f64) -> f64 {
        let mut p = (c - self.start) * self.s;
        for b in &self.breaks {
            if c <= b.from {
                break;
            }
            let full = (b.to - b.from) * self.s;
            let inside = js::min(c, b.to) - b.from;
            p -= inside * self.s - inside / (b.to - b.from) * js::min(BREAK_GAP, full);
        }
        p
    }
    /// The model coordinate at paper millimetres p.
    pub fn inv(&self, p: f64) -> f64 {
        let (mut c0, mut p0) = (self.start, 0.0);
        for b in &self.breaks {
            let a = self.fwd(b.from);
            if p <= a {
                return c0 + (p - p0) / self.s;
            }
            let z = self.fwd(b.to);
            if p <= z {
                return b.from + (p - a) / (z - a) * (b.to - b.from);
            }
            c0 = b.to;
            p0 = z;
        }
        c0 + (p - p0) / self.s
    }
}

/// A placed view: `viewMap({ id, x, y, s, box, basis, breaks, kind, parent })`.
#[derive(Clone, Debug)]
pub struct ViewMap {
    pub id: String,
    pub kind: String,
    pub parent: Option<String>,
    pub x: f64,
    pub y: f64,
    pub s: f64,
    /// `box` = [u0, v0, u1, v1].
    pub boxed: [f64; 4],
    pub basis: Option<Basis>,
    /// `basis.turned`.
    pub turned: bool,
    pub breaks: Vec<Break>,
    pub w: f64,
    pub h: f64,
    u: AxisMap,
    wv: AxisMap,
}

fn breaks_of(v: Option<&Value>) -> Vec<Break> {
    jv::arr(v)
        .iter()
        .map(|b| Break { axis: jv::s(b, "axis").chars().next().unwrap_or(' '), from: jv::n(b, "from"), to: jv::n(b, "to") })
        .collect()
}
fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

impl ViewMap {
    /// `viewMap(e)` from the JSON object the JS holds.
    pub fn from_json(e: &Value) -> ViewMap {
        let g = |k: &str| jv::n(e.get("box").unwrap_or(&Value::Null), k);
        let boxed = [g("u0"), g("v0"), g("u1"), g("v1")];
        let basis = e.get("basis").filter(|b| jv::truthy(Some(b))).map(|b| Basis {
            right: v3(b.get("right")),
            up: v3(b.get("up")),
            dir: v3(b.get("dir")),
        });
        let turned = jv::truthy(e.get("basis").and_then(|b| b.get("turned")));
        let parent = if jv::truthy(e.get("parent")) { Some(js::string_of(e.get("parent"))) } else { None };
        ViewMap::new(
            jv::s(e, "id"),
            jv::s(e, "kind"),
            parent,
            jv::n(e, "x"),
            jv::n(e, "y"),
            jv::n(e, "s"),
            boxed,
            basis,
            turned,
            breaks_of(e.get("breaks")),
        )
    }
    /// `viewMap` from its parts.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        kind: &str,
        parent: Option<String>,
        x: f64,
        y: f64,
        s: f64,
        boxed: [f64; 4],
        basis: Option<Basis>,
        turned: bool,
        breaks: Vec<Break>,
    ) -> ViewMap {
        let ub: Vec<Break> = breaks.iter().filter(|b| b.axis == 'u').cloned().collect();
        let vb: Vec<Break> = breaks.iter().filter(|b| b.axis == 'v').cloned().collect();
        let u = axis_map(boxed[0], s, &ub);
        let wv = axis_map(boxed[1], s, &vb);
        let (w, h) = (u.fwd(boxed[2]), wv.fwd(boxed[3]));
        ViewMap { id: id.into(), kind: kind.into(), parent, x, y, s, boxed, basis, turned, breaks, w, h, u, wv }
    }
    /// `toSheet(u, v)`.
    pub fn to_sheet(&self, u: f64, v: f64) -> P2 {
        [self.x + self.u.fwd(u), self.y + self.wv.fwd(v)]
    }
    /// `fromSheet(x, y)`.
    pub fn from_sheet(&self, x: f64, y: f64) -> P2 {
        [self.u.inv(x - self.x), self.wv.inv(y - self.y)]
    }
    /// `project(p)`: a model point seen in this view (none: a flat pattern has no model basis).
    pub fn project(&self, p: V3) -> Option<P2> {
        self.basis.map(|b| [v::dot(p, b.right), v::dot(p, b.up)])
    }
    /// `modelToSheet(p)`.
    pub fn model_to_sheet(&self, p: V3) -> Option<P2> {
        self.project(p).map(|q| self.to_sheet(q[0], q[1]))
    }
    /// `ray(u, v)`: the model line seen end-on at (u, v): o + k d, d toward the viewer.
    pub fn ray(&self, u: f64, vv: f64) -> Option<(V3, V3)> {
        self.basis.map(|b| (v::add(v::mul(b.right, u), v::mul(b.up, vv)), b.dir))
    }
    /// `hidden(u, v)`: inside a stretch a break takes away.
    pub fn hidden(&self, u: f64, vv: f64) -> bool {
        let gap = |l: &[Break], c: f64| l.iter().any(|b| c > b.from + 1e-9 && c < b.to - 1e-9);
        gap(&self.u.breaks, u) || gap(&self.wv.breaks, vv)
    }
    /// `split(segs)`: view segments with the broken-away stretches cut out.
    pub fn split(&self, segs: &[[f64; 4]]) -> Vec<[f64; 4]> {
        split_at_breaks(segs, &self.breaks)
    }
}

/// `splitAtBreaks(segs, breaks)`: segments [u1, v1, u2, v2] with every stretch inside a break removed.
pub fn split_at_breaks(segs: &[[f64; 4]], breaks: &[Break]) -> Vec<[f64; 4]> {
    let mut out: Vec<[f64; 4]> = segs.to_vec();
    for b in breaks {
        let i = if b.axis == 'u' { 0 } else { 1 };
        let mut next: Vec<[f64; 4]> = Vec::new();
        for g in &out {
            let (a, z) = (g[i], g[i + 2]);
            let (lo, hi) = (js::min(a, z), js::max(a, z));
            if hi <= b.from || lo >= b.to {
                next.push(*g);
                continue;
            }
            let at = |c: f64| {
                let k = (c - a) / (z - a);
                [g[0] + (g[2] - g[0]) * k, g[1] + (g[3] - g[1]) * k]
            };
            let mut keep = |p: P2, q: P2| {
                if js::hypot2(q[0] - p[0], q[1] - p[1]) > 1e-9 {
                    next.push([p[0], p[1], q[0], q[1]]);
                }
            };
            if lo < b.from {
                let p = if a < z { [g[0], g[1]] } else { [g[2], g[3]] };
                keep(p, at(b.from));
            }
            if hi > b.to {
                let q = if a < z { [g[2], g[3]] } else { [g[0], g[1]] };
                keep(at(b.to), q);
            }
        }
        out = next;
    }
    out
}

/// `paperSize(box, s, breaks)`: the paper size of a view at a scale, with its breaks.
pub fn paper_size(boxed: [f64; 4], s: f64, breaks: &[Break]) -> P2 {
    let m = ViewMap::new("", "", None, 0.0, 0.0, s, boxed, None, false, breaks.to_vec());
    [m.w, m.h]
}
