//! site3d-corridor-body.js (0.17.0, 0.14 FX.1020, s-3212 follow-up): every design part of a corridor as closed meshes in the 3D
//! view: pavement courses at their thickness, template components, side slopes (tinted cut or fill), and any other stretch of the
//! section as a slab [`SLAB_M`] thick; at the corridor's first and last section a face closes the space down (or up) to the existing
//! ground. [`corridor_body_mesh`] writes through a [`Sink`] (the scene's builder, or a [`crate::site3d_clip::ClipBuilder`] that caps
//! what it cuts). Sections are the JS objects (`det` points with code and layers, `comps`, `tie`), read from JSON.

use std::collections::HashMap;

use serde_json::Value;

use crate::geo::P2;
use crate::js::{arr, number, to_js_string, truthy};
use crate::massing::triangulate;
use crate::site3d_clip::{Sink, in_ring};
use crate::site3d_landscape::{Owner, Palette, rgb_of};

/// `COURSE_COLORS`.
pub const COURSE_COLORS: [(&str, &str); 12] = [
    ("surface", "#34373b"),
    ("binder", "#4a4d52"),
    ("base", "#8f8b82"),
    ("subbase", "#a79f8c"),
    ("capping", "#b59f78"),
    ("other", "#9a9a9a"),
    ("concrete", "#c4c0b6"),
    ("wall", "#9c9488"),
    ("topsoil", "#6b5236"),
    ("gravel", "#a9abae"),
    ("cut", "#a07f58"),
    ("fill", "#8aa05a"),
];
/// `MAX_BODY_TRIANGLES`.
pub const MAX_BODY_TRIANGLES: usize = 1_200_000;
/// `SLAB_M`: the depth of a stretch that has no courses of its own, in metres.
pub const SLAB_M: f64 = 0.15;

/// `COURSE_COLORS[name]` (undefined → `None`).
pub fn course_color(name: &str) -> Option<&'static str> {
    COURSE_COLORS.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

fn fin(v: f64) -> bool {
    v.is_finite()
}
/// A JS value that is a finite number, else NaN (a missing or non-number coordinate).
fn nf(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
/// `String(v || '')` for the text tests.
fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(Some(x)) => to_js_string(x),
        _ => String::new(),
    }
}

/// `isGravel(p)`: is this course, component or layer gravel (by its name or material)?
pub fn is_gravel(material: Option<&Value>, name: Option<&Value>) -> bool {
    let words: Vec<String> = [crate::tr!("tpl.mat.gravel"), crate::tr!("tpl.mat.aggregate")].iter().map(|w| w.to_lowercase()).collect();
    [material, name].iter().any(|v| {
        let s = text_of(*v).to_lowercase();
        s.contains("gravel") || s.contains("aggregate") || s.contains("crushed") || words.contains(&s)
    })
}

/// One point of a section side: `{x, y, z, code, layers, open}`.
#[derive(Clone, Debug)]
struct Pt {
    x: f64,
    y: f64,
    z: f64,
    code: Option<String>,
    layers: Vec<Value>,
    open: bool,
}
impl Pt {
    fn is_dl(&self) -> bool {
        self.code.as_deref() == Some("DL")
    }
}

/// One component of a section side (`sec.comps[side]`).
#[derive(Clone, Debug)]
pub struct Comp {
    pub key: String,
    pub kind: Option<String>,
    pub material: Option<Value>,
    pub name: Option<Value>,
    /// `{o, z}` per corner
    pub poly: Vec<(f64, f64)>,
    /// the component as the section holds it (`tpl`, `name` … for the element styles' colour)
    pub raw: Value,
}
impl Comp {
    fn read(v: &Value) -> Comp {
        Comp {
            key: v.get("key").map_or_else(|| "undefined".to_string(), |k| serde_json::to_string(k).unwrap_or_default()),
            kind: v.get("kind").and_then(Value::as_str).map(str::to_string),
            material: v.get("material").cloned(),
            name: v.get("name").cloned(),
            poly: arr(v.get("poly")).iter().map(|p| (nf(p.get("o")), nf(p.get("z")))).collect(),
            raw: v.clone(),
        }
    }
}

struct Sec<'a> {
    v: &'a Value,
    tie: bool,
}
impl<'a> Sec<'a> {
    fn of(v: &'a Value) -> Sec<'a> {
        Sec { v, tie: truthy(v.get("tie")) }
    }
    fn det(&self, s: &str) -> Option<&'a Vec<Value>> {
        self.v.get("det").and_then(|d| d.get(s)).and_then(Value::as_array)
    }
    /// `side(sec, s)`.
    fn side(&self, s: &str) -> Vec<Pt> {
        if let Some(det) = self.det(s) {
            return det
                .iter()
                .enumerate()
                .map(|(i, q)| Pt {
                    x: nf(q.get("x")),
                    y: nf(q.get("y")),
                    z: nf(q.get("z")),
                    code: if i > 0 { q.get("code").and_then(Value::as_str).map(str::to_string) } else { Some("CL".to_string()) },
                    layers: arr(q.get("layers")).to_vec(),
                    open: truthy(q.get("open")),
                })
                .collect();
        }
        match self.v.get(s).and_then(Value::as_array) {
            Some(a) => ["CL", "EOP", "SH", "DL"]
                .iter()
                .enumerate()
                .map(|(i, code)| {
                    let q = a.get(i);
                    Pt {
                        x: nf(q.and_then(|q| q.get("x"))),
                        y: nf(q.and_then(|q| q.get("y"))),
                        z: nf(q.and_then(|q| q.get("z"))),
                        code: Some((*code).to_string()),
                        layers: arr(q.and_then(|q| q.get("layers"))).to_vec(),
                        open: false,
                    }
                })
                .collect(),
            None => Vec::new(),
        }
    }
    /// `frame(sec, s)`: the section's own axis on one side.
    fn frame(&self, s: &str) -> Option<Frame> {
        let det = self.det(s)?;
        if det.len() < 2 {
            return None;
        }
        let (a, b) = (det.first()?, det.get(1)?);
        let (x, y) = (nf(a.get("x")), nf(a.get("y")));
        let (dx, dy) = (nf(b.get("x")) - x, nf(b.get("y")) - y);
        let len = crate::js::hypot2(dx, dy);
        (len > 1e-9).then_some(Frame { x, y, ux: dx / len, uy: dy / len })
    }
    fn comps(&self, key: &str, s: &str) -> Option<Vec<Comp>> {
        self.v.get(key).and_then(|c| c.get(s)).and_then(Value::as_array).map(|a| a.iter().map(Comp::read).collect())
    }
}

#[derive(Clone, Copy)]
struct Frame {
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
}
fn offset_of(f: &Frame, x: f64, y: f64) -> f64 {
    (x - f.x) * f.ux + (y - f.y) * f.uy
}

type LFn<'a> = &'a dyn Fn(f64, f64, f64) -> [f64; 3];

fn part_color(code: Option<&str>, c: &Palette) -> String {
    let code = code.unwrap_or("");
    let key = if code.starts_with("SH") {
        "shoulder"
    } else if ["FL", "TOC", "BOC", "BC"].iter().any(|p| code.starts_with(p)) {
        "concrete"
    } else if code.starts_with("STRIP") {
        "strip"
    } else if code.starts_with("WALK") {
        "walk"
    } else {
        "asphalt"
    };
    c.get(key).to_string()
}

/// One flat triangle; `up` turns it to face upward / downward, `None` keeps the winding as given. 1 when drawn.
fn tri(b: &mut dyn Sink, a: [f64; 3], bb: [f64; 3], cc: [f64; 3], col: [f64; 3], up: Option<bool>) -> usize {
    let (mut bb, mut cc) = (bb, cc);
    let u = [bb[0] - a[0], bb[1] - a[1], bb[2] - a[2]];
    let v = [cc[0] - a[0], cc[1] - a[1], cc[2] - a[2]];
    let (mut nx, mut ny, mut nz) = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]);
    let l = crate::js::hypot3(nx, ny, nz);
    if !(l > 1e-12) {
        return 0;
    }
    if (up == Some(true) && nz < 0.0) || (up == Some(false) && nz > 0.0) {
        nx = -nx;
        ny = -ny;
        nz = -nz;
        std::mem::swap(&mut bb, &mut cc);
    }
    let n = [nx / l, ny / l, nz / l];
    let (i0, i1, i2) = (b.vert(a, n, col), b.vert(bb, n, col), b.vert(cc, n, col));
    b.tri(i0, i1, i2);
    1
}
fn quad(b: &mut dyn Sink, a: [f64; 3], bb: [f64; 3], c: [f64; 3], d: [f64; 3], col: [f64; 3], up: Option<bool>) -> usize {
    tri(b, a, bb, c, col, up) + tri(b, a, c, d, col, up)
}

/// One closed solid between the stretch a0-a1 of one section and b0-b1 of the next, from depth d0 to d1 below its top.
#[allow(clippy::too_many_arguments)]
fn slab(b: &mut dyn Sink, l: LFn, a0: &Pt, a1: &Pt, b0: &Pt, b1: &Pt, d0: f64, d1: f64, col: [f64; 3]) -> usize {
    let p = |q: &Pt, d: f64| l(q.x, q.y, q.z - d);
    b.body();
    let n = quad(b, p(a0, d0), p(a1, d0), p(b1, d0), p(b0, d0), col, Some(true))
        + quad(b, p(a0, d1), p(b0, d1), p(b1, d1), p(a1, d1), col, Some(false))
        + quad(b, p(a1, d0), p(a1, d1), p(b1, d1), p(b1, d0), col, None)
        + quad(b, p(a0, d0), p(b0, d0), p(b0, d1), p(a0, d1), col, None)
        + quad(b, p(a0, d0), p(a0, d1), p(a1, d1), p(a1, d0), col, None)
        + quad(b, p(b0, d0), p(b1, d0), p(b1, d1), p(b0, d1), col, None);
    b.end_body();
    n
}

/// The lowest elevation the named components reach at offset o (their underside there), or `None`.
fn underside(polys: &[&Vec<(f64, f64)>], o: f64) -> Option<f64> {
    let mut low: Option<f64> = None;
    for poly in polys {
        for (i, p) in poly.iter().enumerate() {
            let Some(q) = poly.get((i + 1) % poly.len()) else { continue };
            if (p.0 - o) * (q.0 - o) > 0.0 {
                continue;
            }
            let z = if (q.0 - p.0).abs() < 1e-9 { p.1.min(q.1) } else { p.1 + ((q.1 - p.1) * (o - p.0)) / (q.0 - p.0) };
            if low.is_none_or(|l| z < l) {
                low = Some(z);
            }
        }
    }
    low
}

/// `n` layers' total thickness.
fn layers_total(layers: &[Value]) -> f64 {
    layers.iter().fold(0.0, |d, l| d + nz(number(l.get("t"))))
}
/// `Number(x) || 0`.
fn nz(n: f64) -> f64 {
    if n == 0.0 || n.is_nan() { 0.0 } else { n }
}

/// At an end of the corridor: the face between the underside of the section and the existing ground.
fn end_face(b: &mut dyn Sink, sec: &Sec, s: &str, l: LFn, c: &Palette, th: f64, ground: &dyn Fn(f64, f64) -> Option<f64>) -> usize {
    if sec.tie {
        return 0;
    }
    let a = sec.side(s);
    let f = sec.frame(s);
    let comps = sec.comps("comps", s).unwrap_or_default();
    let polys: Vec<&Vec<(f64, f64)>> = comps.iter().map(|c| &c.poly).collect();
    let mut n = 0;
    for j in 1..a.len() {
        let (Some(p0), Some(p1)) = (a.get(j - 1), a.get(j)) else { continue };
        if !(fin(p0.z) && fin(p1.z)) || crate::js::hypot2(p1.x - p0.x, p1.y - p0.y) < 1e-6 {
            continue;
        }
        let depth = if !p1.is_dl() && !p1.layers.is_empty() { layers_total(&p1.layers) } else { th };
        let pts: Vec<(f64, f64, f64, Option<f64>)> = [0.0, 0.25, 0.5, 0.75, 1.0]
            .iter()
            .map(|u| {
                let x = p0.x + (p1.x - p0.x) * u;
                let y = p0.y + (p1.y - p0.y) * u;
                let z = p0.z + (p1.z - p0.z) * u;
                let low = match &f {
                    Some(fr) if !p1.is_dl() && !polys.is_empty() => underside(&polys, offset_of(fr, x, y)),
                    _ => None,
                };
                (x, y, low.filter(|v| *v < z).unwrap_or(z - depth), ground(x, y))
            })
            .collect();
        for m in 1..pts.len() {
            let (Some(p), Some(q)) = (pts.get(m - 1), pts.get(m)) else { continue };
            let (Some(pg), Some(qg)) = (p.3.filter(|v| fin(*v)), q.3.filter(|v| fin(*v))) else { continue };
            let key = if p.2 + q.2 > pg + qg { "cb:fill" } else { "cb:cut" };
            let fallback = course_color(&key[3..]).unwrap_or("#9a9a9a");
            let hex = if c.get(key).is_empty() { fallback } else { c.get(key) };
            n += quad(b, l(p.0, p.1, p.2), l(p.0, p.1, pg), l(q.0, q.1, qg), l(q.0, q.1, q.2), rgb_of(hex), None);
        }
    }
    n
}

/// One corridor as `site3d.js` `siteInput` builds it: id, name, its sections and the corner fills.
pub struct CorridorIn<'a> {
    pub id: Option<Value>,
    pub name: Option<Value>,
    pub sections: &'a [Value],
    pub corner_fill: &'a [Value],
}

/// Options of [`corridor_body_mesh`] (`{ k, compColor, groundAt }`).
pub struct BodyOpts<'a> {
    /// metres per project unit
    pub k: f64,
    pub comp_color: Option<&'a dyn Fn(&Comp) -> Option<String>>,
    pub ground_at: Option<&'a dyn Fn(f64, f64) -> Option<f64>>,
}
impl Default for BodyOpts<'_> {
    fn default() -> Self {
        BodyOpts { k: 1.0, comp_color: None, ground_at: None }
    }
}

fn color_of(c: &Palette, name: &str) -> [f64; 3] {
    let key = format!("cb:{name}");
    let hex = if !c.get(&key).is_empty() {
        c.get(&key)
    } else {
        course_color(name).unwrap_or_else(|| course_color("other").unwrap_or("#9a9a9a"))
    };
    rgb_of(hex)
}

/// `corridorBodyMesh(B, corridors, L, C, { k, compColor, groundAt })` → triangle count.
pub fn corridor_body_mesh(b: &mut dyn Sink, corridors: &[CorridorIn], l: LFn, c: &Palette, o: &BodyOpts) -> usize {
    let mut n = 0usize;
    let th = SLAB_M / o.k;
    let eps = 0.02 / o.k;
    for cor in corridors {
        let secs: Vec<Sec> = cor.sections.iter().map(Sec::of).collect();
        if secs.len() < 2 {
            continue;
        }
        b.owner(Owner { kind: "alignment".into(), id: cor.id.clone(), name: cor.name.clone() });
        let mut i = 0;
        while i + 1 < secs.len() && n < MAX_BODY_TRIANGLES {
            for s in ["L", "R"] {
                let (Some(si), Some(sj)) = (secs.get(i), secs.get(i + 1)) else { continue };
                if si.tie && sj.tie {
                    continue;
                }
                let a = si.side(s);
                let bs = sj.side(s);
                let mut by_code: HashMap<Option<String>, usize> = HashMap::new();
                for (j, q) in bs.iter().enumerate() {
                    by_code.insert(q.code.clone(), j);
                }
                let f = si.frame(s);
                let comps = si.comps("comps", s).unwrap_or_default();
                for j in 1..a.len() {
                    let (Some(a0), Some(a1)) = (a.get(j - 1), a.get(j)) else { continue };
                    let (Some(&jb), Some(&jb0)) = (by_code.get(&a1.code), by_code.get(&a0.code)) else { continue };
                    let (Some(b0), Some(b1)) = (bs.get(jb0), bs.get(jb)) else { continue };
                    if ![a0, a1, b0, b1].iter().all(|q| fin(q.z)) {
                        continue;
                    }
                    if a1.open && b1.open {
                        n += slab(b, l, a0, a1, b0, b1, 0.0, th, rgb_of(c.get("asphalt")));
                        continue;
                    }
                    if a1.is_dl() {
                        n += slab(b, l, a0, a1, b0, b1, 0.0, th, color_of(c, if a1.z - a0.z > 0.0 { "cut" } else { "fill" }));
                        continue;
                    }
                    if !a1.layers.is_empty() {
                        let mut d = 0.0;
                        for ly in &a1.layers {
                            let d0 = d;
                            d += nz(number(ly.get("t")));
                            if d > d0 {
                                let col = if is_gravel(ly.get("material"), ly.get("name")) {
                                    color_of(c, "gravel")
                                } else {
                                    let course = text_of(ly.get("course"));
                                    color_of(c, if course.is_empty() { "other" } else { &course })
                                };
                                n += slab(b, l, a0, a1, b0, b1, d0, d, col);
                            }
                        }
                        if d > 0.0 {
                            continue;
                        }
                    }
                    if let Some(fr) = &f
                        && !comps.is_empty()
                    {
                        let off = (offset_of(fr, a0.x, a0.y) + offset_of(fr, a1.x, a1.y)) / 2.0;
                        let z = (a0.z + a1.z) / 2.0 - eps;
                        if comps.iter().any(|cp| {
                            let ring: Vec<[f64; 2]> = cp.poly.iter().map(|p| [p.0, p.1]).collect();
                            in_ring(off, z, &ring)
                        }) {
                            continue;
                        }
                    }
                    let col = rgb_of(&part_color(a1.code.as_deref(), c));
                    if crate::js::hypot2(a1.x - a0.x, a1.y - a0.y) < eps && (a1.z - a0.z).abs() > eps {
                        n += quad(b, l(a0.x, a0.y, a0.z), l(a1.x, a1.y, a1.z), l(b1.x, b1.y, b1.z), l(b0.x, b0.y, b0.z), col, None);
                    } else {
                        n += slab(b, l, a0, a1, b0, b1, 0.0, th, col);
                    }
                }
            }
            i += 1;
        }
        // 0.12 SU.1937c: the pavement inside each curb return of a junction
        for fill in cor.corner_fill {
            for tri3 in arr(fill.get("fan")) {
                let pt = |k: usize| -> [f64; 3] {
                    let q = tri3.get(k);
                    [nf(q.and_then(|q| q.get("x"))), nf(q.and_then(|q| q.get("y"))), nf(q.and_then(|q| q.get("z")))]
                };
                let (pa, pb, pd) = (pt(0), pt(1), pt(2));
                let col = rgb_of(c.get("asphalt"));
                let pp = |q: [f64; 3], dz: f64| l(q[0], q[1], q[2] - dz);
                b.body();
                n += tri(b, pp(pa, 0.0), pp(pb, 0.0), pp(pd, 0.0), col, Some(true))
                    + tri(b, pp(pa, th), pp(pd, th), pp(pb, th), col, Some(false));
                for (p, q) in [(pa, pb), (pb, pd), (pd, pa)] {
                    n += quad(b, pp(p, 0.0), pp(p, th), pp(q, th), pp(q, 0.0), col, None);
                }
                b.end_body();
            }
        }
        n += component_mesh(b, &secs, l, c, MAX_BODY_TRIANGLES.saturating_sub(n), o.comp_color);
        if let Some(g) = o.ground_at {
            for s in ["L", "R"] {
                for sec in [secs.first(), secs.last()].into_iter().flatten() {
                    n += end_face(b, sec, s, l, c, th, g);
                }
            }
        }
    }
    n
}

/// s-3212: the closed shapes a corridor template names (`sec.comps`) as closed solids from section to section.
fn component_mesh(
    b: &mut dyn Sink,
    secs: &[Sec],
    l: LFn,
    c: &Palette,
    room: usize,
    comp_color: Option<&dyn Fn(&Comp) -> Option<String>>,
) -> usize {
    let mut n = 0usize;
    let ring =
        |f: &Frame, poly: &[(f64, f64)]| -> Vec<[f64; 3]> { poly.iter().map(|p| l(f.x + f.ux * p.0, f.y + f.uy * p.0, p.1)).collect() };
    let centre = |pts: &[[f64; 3]]| -> [f64; 3] {
        let m = pts.len() as f64;
        pts.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / m, a[1] + p[1] / m, a[2] + p[2] / m])
    };
    // a triangle wound so that it faces away from `from`
    fn out(b: &mut dyn Sink, n: &mut usize, a: [f64; 3], bb: [f64; 3], cc: [f64; 3], col: [f64; 3], from: [f64; 3]) {
        let u = [bb[0] - a[0], bb[1] - a[1], bb[2] - a[2]];
        let v = [cc[0] - a[0], cc[1] - a[1], cc[2] - a[2]];
        let (nx, ny, nz) = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]);
        let away = nx * (a[0] - from[0]) + ny * (a[1] - from[1]) + nz * (a[2] - from[2]);
        *n += if away < 0.0 { tri(b, a, cc, bb, col, None) } else { tri(b, a, bb, cc, col, None) };
    }
    for s in ["L", "R"] {
        let mut i = 0;
        while i + 1 < secs.len() && n < room {
            let (Some(a), Some(bsec)) = (secs.get(i), secs.get(i + 1)) else { break };
            i += 1;
            if a.tie && bsec.tie {
                continue;
            }
            let (Some(fa), Some(fb)) = (a.frame(s), bsec.frame(s)) else { continue };
            let ac = a.comps("comps", s).unwrap_or_default();
            let bc = bsec.comps("compsBefore", s).or_else(|| bsec.comps("comps", s)).unwrap_or_default();
            let mut bmap: HashMap<&str, &Comp> = HashMap::new();
            for x in &bc {
                bmap.insert(x.key.as_str(), x);
            }
            for p in &ac {
                let Some(q) = bmap.get(p.key.as_str()) else { continue };
                if q.poly.len() != p.poly.len() {
                    continue;
                }
                let col_hex = comp_color
                    .and_then(|f| f(p))
                    .filter(|h| !h.is_empty())
                    .or_else(|| {
                        if is_gravel(p.material.as_ref(), p.name.as_ref()) {
                            Some(if c.get("cb:gravel").is_empty() {
                                course_color("gravel").unwrap_or("").to_string()
                            } else {
                                c.get("cb:gravel").to_string()
                            })
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        let kind = p.kind.clone().unwrap_or_else(|| "undefined".to_string());
                        let h = c.get(&format!("cb:{kind}"));
                        if !h.is_empty() { Some(h.to_string()) } else { course_color(&kind).map(str::to_string) }
                    })
                    .unwrap_or_else(|| course_color("other").unwrap_or("").to_string());
                let col = rgb_of(&col_hex);
                let pp = ring(&fa, &p.poly);
                let qq = ring(&fb, &q.poly);
                let all: Vec<[f64; 3]> = pp.iter().chain(qq.iter()).copied().collect();
                let mid = centre(&all);
                b.body();
                for kk in 0..pp.len() {
                    let m = (kk + 1) % pp.len();
                    let (Some(&pk), Some(&pm), Some(&qk), Some(&qm)) = (pp.get(kk), pp.get(m), qq.get(kk), qq.get(m)) else { continue };
                    out(b, &mut n, pk, pm, qm, col, mid);
                    out(b, &mut n, pk, qm, qk, col, mid);
                }
                for (pts, poly) in [(&pp, &p.poly), (&qq, &q.poly)] {
                    let flat: Vec<P2> = poly.iter().map(|v| P2 { x: v.0, y: v.1 }).collect();
                    let idx = triangulate(&flat);
                    let mut t = 0;
                    while t + 2 < idx.len() {
                        let g = |m: usize| idx.get(t + m).and_then(|&q| pts.get(q)).copied().unwrap_or([0.0; 3]);
                        out(b, &mut n, g(0), g(1), g(2), col, mid);
                        t += 3;
                    }
                }
                b.end_body();
            }
        }
    }
    n
}
