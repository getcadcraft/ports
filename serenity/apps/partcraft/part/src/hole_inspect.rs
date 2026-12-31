//! hole-inspect.js — Inspect holes (DOM-free): the geometry helpers of the hole inspector, over a triangle mesh (`positions` x y z per
//! vertex, `indices` three per triangle) and a hole's axis `(o, d)`: a point's place about the axis, the extent of some triangles, the
//! triangles near an axis, whether a wall of a given radius is there, the hand of a thread form cut round an axis, a tapped hole's thread,
//! a body mirror's plane, and the list as CSV.
//!
//! Not ported here: `inspectHoles`, `joinSteps` and `stepPlaces`. They stand on `hole-stages.js` (`stepSpans`, `profile`, `letters`: wave 5
//! slice P2 owns that module) and on drawing.js `holeGroups(part, regen)`, which reads the regenerated part's `regen` record (mesh with
//! `triFace`, faces, `holeAxes`, `threads`, `results`): a kernel product with no Rust counterpart.

use crate::design_features::hole_form;
use crate::vec::{self as v, V3};
use crate::{js, jv, threads, threads_inch};
use serde_json::Value;
use std::collections::HashSet;

/// `KINDS`: a Hole feature's kind as the list names it.
pub const KINDS: [(&str, &str); 8] = [
    ("simple", "plain"),
    ("cbore", "cbore"),
    ("csink", "csink"),
    ("tapped", "tapped"),
    ("nut", "nut"),
    ("insert", "insert"),
    ("selftap", "selftap"),
    ("rivetnut", "rivetnut"),
];

/// A triangle mesh.
#[derive(Clone, Copy, Debug)]
pub struct TriMesh<'a> {
    pub positions: &'a [f64],
    pub indices: &'a [u32],
}

impl TriMesh<'_> {
    /// `pointOf(P, i)`: vertex `i` (NaN where it does not exist).
    pub fn point(&self, i: u32) -> V3 {
        let b = usize::try_from(i).unwrap_or(usize::MAX).saturating_mul(3);
        let g = |k: usize| self.positions.get(b.saturating_add(k)).copied().unwrap_or(f64::NAN);
        [g(0), g(1), g(2)]
    }
    /// Corner `k` of triangle `t`.
    pub fn corner(&self, t: usize, k: usize) -> V3 {
        self.point(self.indices.get(t.saturating_mul(3).saturating_add(k)).copied().unwrap_or(u32::MAX))
    }
    /// The vertex number at corner `k` of triangle `t`.
    pub fn index(&self, t: usize, k: usize) -> u32 {
        self.indices.get(t.saturating_mul(3).saturating_add(k)).copied().unwrap_or(u32::MAX)
    }
    /// How many triangles.
    pub fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// `polar(p, o, d)`: a point's distance from the axis (o, d) and its place along it.
pub fn polar(p: V3, o: V3, d: V3) -> [f64; 2] {
    let w = v::sub(p, o);
    let h = v::dot(w, d);
    [v::len(v::sub(w, v::mul(d, h))), h]
}

/// An axis line written one way.
#[derive(Clone, Copy, Debug)]
pub struct Canon {
    pub o: V3,
    pub d: V3,
    pub shift: f64,
    pub flip: bool,
}
/// `canonical(o, d)`: d's first non-zero part positive, o the foot from the origin; flip = the places along it changed sign.
pub fn canonical(o: V3, d: V3) -> Canon {
    let mut u = v::norm(d);
    let mut flip = false;
    if u[0] < -1e-9 || (js::abs(u[0]) <= 1e-9 && (u[1] < -1e-9 || (js::abs(u[1]) <= 1e-9 && u[2] < 0.0))) {
        u = v::mul(u, -1.0);
        flip = true;
    }
    let h = v::dot(o, u);
    Canon { o: v::sub(o, v::mul(u, h)), d: u, shift: h, flip }
}

/// `sameLine(a, b)`: two axes on one line (1e-3 mm, 1e-8 in the cosine).
pub fn same_line(a_o: V3, a_d: V3, b_o: V3, b_d: V3) -> bool {
    v::len(v::sub(a_o, b_o)) < 1e-3 && js::abs(v::dot(a_d, b_d)) > 1.0 - 1e-8
}
/// `touch(a, b, tol)`: two spans `[lo, hi]` that touch.
pub fn touch(a: [f64; 2], b: [f64; 2], tol: f64) -> bool {
    a[0] <= b[1] + tol && b[0] <= a[1] + tol
}

/// `extent(mesh, tris, o, d)`: the extent along the axis and the farthest radius of some triangles.
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    pub lo: f64,
    pub hi: f64,
    pub reach: f64,
}
pub fn extent(mesh: &TriMesh, tris: &[usize], o: V3, d: V3) -> Extent {
    let (mut lo, mut hi, mut reach) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    for &t in tris {
        for k in 0..3 {
            let [r, h] = polar(mesh.corner(t, k), o, d);
            if h < lo {
                lo = h;
            }
            if h > hi {
                hi = h;
            }
            if r > reach {
                reach = r;
            }
        }
    }
    Extent { lo, hi, reach }
}

/// `trisNear(mesh, o, d, reach, lo, hi, tol)`: the triangles lying wholly within `reach` of the axis between lo and hi.
pub fn tris_near(mesh: &TriMesh, o: V3, d: V3, reach: f64, lo: f64, hi: f64, tol: f64) -> Vec<usize> {
    (0..mesh.tri_count())
        .filter(|&t| {
            (0..3).all(|k| {
                let [r, h] = polar(mesh.corner(t, k), o, d);
                r <= reach + tol && h >= lo - tol && h <= hi + tol
            })
        })
        .collect()
}

/// `hasWall(mesh, o, d, r, rMax, lo, hi, tol)`: is there a wall of radius r (to rMax for a thread) round this axis in the mesh?
pub fn has_wall(mesh: &TriMesh, o: V3, d: V3, r: f64, r_max: f64, lo: f64, hi: f64, tol: f64) -> bool {
    let sag = r * 0.02;
    let threaded = r_max > r + tol;
    let mut found = 0;
    for t in tris_near(mesh, o, d, r_max, lo, hi, tol) {
        let q = [mesh.corner(t, 0), mesh.corner(t, 1), mesh.corner(t, 2)];
        if q.iter().any(|&p| polar(p, o, d)[0] < r - sag - tol) {
            continue;
        }
        if !threaded {
            let nv = v::cross(v::sub(q[1], q[0]), v::sub(q[2], q[0]));
            if js::abs(v::dot(nv, d)) > 0.5 * v::len(nv) {
                continue;
            }
        }
        found += 1;
        if found >= 3 {
            return true;
        }
    }
    false
}

/// `measureHand(mesh, tris, o, d, { pitch, starts, radius })`: the hand of the thread form cut round the axis: the vertices on the
/// groove's root keep z/P − n·θ/2π constant on a right-hand thread and z/P + n·θ/2π on a left-hand one (n starts). Whichever phase
/// gathers is the hand; None when neither does.
pub fn measure_hand(mesh: &TriMesh, tris: &[usize], o: V3, d: V3, pitch: f64, starts: f64, radius: f64) -> Option<&'static str> {
    let a = v::norm(d);
    let x = v::norm(if js::abs(a[0]) < 0.9 { v::cross(a, [1.0, 0.0, 0.0]) } else { v::cross(a, [0.0, 1.0, 0.0]) });
    let y = v::cross(a, x);
    let mut seen: HashSet<u32> = HashSet::new();
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut top = 0.0;
    for &t in tris {
        for k in 0..3 {
            let i = mesh.index(t, k);
            if !seen.insert(i) {
                continue;
            }
            let w = v::sub(mesh.point(i), o);
            let z = v::dot(w, a);
            let q = v::sub(w, v::mul(a, z));
            let r = v::len(q);
            if r > radius {
                continue;
            }
            if r > top {
                top = r;
            }
            pts.push([r, z, js::atan2(v::dot(q, y), v::dot(q, x))]);
        }
    }
    let band = 0.03 * pitch;
    let mut sum = [[0.0f64; 2]; 2];
    let mut n = 0.0;
    for [r, z, th] in pts {
        if r < top - band {
            continue;
        }
        n += 1.0;
        for (k, s) in [-1.0, 1.0].into_iter().enumerate() {
            let ph = 2.0 * std::f64::consts::PI * z / pitch + s * starts * th;
            if let Some(sk) = sum.get_mut(k) {
                sk[0] += js::cos(ph);
                sk[1] += js::sin(ph);
            }
        }
    }
    if n < 12.0 {
        return None;
    }
    let [right, left] = [0, 1].map(|k| sum.get(k).map_or(f64::NAN, |s| js::hypot2(s[0], s[1]) / n));
    if js::max(right, left) < 0.5 || js::abs(right - left) < 0.25 {
        return None;
    }
    Some(if right > left { "right" } else { "left" })
}

/// `tappedThread(f)`: a tapped hole's thread as the list writes it.
pub fn tapped_thread(f: &Value) -> Option<Value> {
    let size = jv::s(f, "size");
    let form = hole_form(size);
    let g = if form == "iso" { threads::thread_dims(form, size) } else { threads_inch::thread_dims_inch(form, size, Some(false)) }?;
    threads_inch::hole_thread(size)?;
    let name = if form == "iso" { format!("{size}×{}", js::num_str(js::fixed_num(g.p, 3))) } else { size.to_string() };
    let modelled = jv::truthy(f.get("modelled"));
    let clearance = if modelled {
        match f.get("clearance") {
            Some(c) if !jv::nullish(Some(c)) => jv::as_num(Some(c)).unwrap_or(f64::NAN),
            _ => 0.1,
        }
    } else {
        0.0
    };
    let td = jv::as_num(f.get("threadDepth")).filter(|x| *x != 0.0 && !x.is_nan());
    let depth = td.filter(|&t| jv::truthy(f.get("through")) || t < jv::n(f, "depth"));
    Some(jv::obj(vec![
        ("name", Value::String(name)),
        ("hand", Value::String("right".into())),
        ("pitch", jv::num(g.p)),
        ("starts", jv::num(1.0)),
        ("major", jv::num(g.d)),
        ("modelled", Value::Bool(modelled)),
        ("clearance", jv::num(clearance)),
        ("depth", depth.map_or(Value::Null, jv::num)),
    ]))
}

/// `COS` and `OFF` of `onLine`.
pub const OFF: f64 = 0.01;
/// `onLine(h, p, u)`: is the line through p along u the hole's line (0.01 mm, 0.1 degree)?
pub fn on_line(h_o: V3, h_d: V3, p: V3, u: V3) -> bool {
    js::abs(v::dot(h_d, v::norm(u))) >= js::cos(0.1 * std::f64::consts::PI / 180.0) && polar(p, h_o, h_d)[0] <= OFF
}

/// `floorAt(mesh, tris, o, d, x, r, tol)`: is there a floor (a flat face square to the axis, inside the bore) at the place x?
pub fn floor_at(mesh: &TriMesh, tris: &[usize], o: V3, d: V3, x: f64, r: f64, tol: f64) -> bool {
    tris.iter().any(|&t| {
        (0..3).all(|k| {
            let [rr, hh] = polar(mesh.corner(t, k), o, d);
            js::abs(hh - x) <= tol && rr <= r + tol
        })
    })
}

/// `extentAt(mesh, tris, o, d, x, tol)`: the farthest radius of the hole's surface points at the place x.
pub fn extent_at(mesh: &TriMesh, tris: &[usize], o: V3, d: V3, x: f64, tol: f64) -> f64 {
    let mut reach = 0.0;
    for &t in tris {
        for k in 0..3 {
            let [r, h] = polar(mesh.corner(t, k), o, d);
            if js::abs(h - x) <= 10.0 * tol && r > reach {
                reach = r;
            }
        }
    }
    reach
}

/// `mirrorPlaneOf(part, regen, f)`: a body mirror's plane in the built part's coordinates `(o, n)`, or None when `f` is not one that
/// built. `result` is `regen.results.get(f.id)`.
pub fn mirror_plane_of(part: &Value, f: &Value, result: Option<&Value>) -> Option<(V3, V3)> {
    if !jv::is_str(f.get("type"), "mirror") || !jv::is_str(f.get("seeds"), "body") {
        return None;
    }
    let res = result?;
    if !jv::is_str(res.get("status"), "ok") {
        return None;
    }
    let v3 = |x: Option<&Value>| -> Option<V3> {
        let a = x?.as_array()?;
        Some([jv::as_num(a.first())?, jv::as_num(a.get(1))?, jv::as_num(a.get(2))?])
    };
    let base = |name: &str| -> Option<V3> {
        match name {
            "right" => Some([1.0, 0.0, 0.0]),
            "top" => Some([0.0, 1.0, 0.0]),
            "front" => Some([0.0, 0.0, 1.0]),
            _ => None,
        }
    };
    let mp = res.get("mirrorPlane").filter(|m| jv::truthy(Some(m)));
    let (mut o, mut n) = if let Some(m) = mp {
        (v3(m.get("o"))?, v3(m.get("n"))?)
    } else {
        let pl = f.get("plane")?;
        if !jv::is_str(pl.get("kind"), "base") {
            return None;
        }
        ([0.0, 0.0, 0.0], base(jv::s(pl, "name"))?)
    };
    if jv::truthy(part.get("mirrored")) {
        o = [-o[0], o[1], o[2]];
        n = [-n[0], n[1], n[2]];
    }
    Some((o, v::norm(n)))
}

/// `holeCsv(header, rows)`: the list as CSV (RFC 4180; a cell a spreadsheet would read as a formula is written as text). Starts with a
/// byte order mark for Ø and ×.
pub fn hole_csv(header: &[Value], rows: &[Vec<Value>]) -> String {
    fn plain_number(s: &str) -> bool {
        let t = s.strip_prefix('-').unwrap_or(s);
        let (int, frac) = match t.split_once('.') {
            Some((a, b)) => (a, Some(b)),
            None => (t, None),
        };
        !int.is_empty()
            && int.bytes().all(|c| c.is_ascii_digit())
            && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|c| c.is_ascii_digit()))
    }
    let cell = |x: &Value| -> String {
        let mut s = js::str_of(Some(x));
        if s.starts_with(['=', '+', '-', '@', '\t', '\r']) && !plain_number(&s) {
            s.insert(0, '\'');
        }
        if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let mut out = String::from("\u{feff}");
    let all: Vec<&[Value]> = std::iter::once(header).chain(rows.iter().map(Vec::as_slice)).collect();
    out.push_str(&all.iter().map(|r| r.iter().map(&cell).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n"));
    out.push_str("\r\n");
    out
}
