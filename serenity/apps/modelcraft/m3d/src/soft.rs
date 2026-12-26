//! `soft/field.js`, `soft/mesher.js`, `soft/soft-mesh.js` and the pure parts of `soft/soft-tool.js` and `soft/soft-mc.js`
//! (0.16.0) — soft shapes: balls, capsules and boxes that melt into each other as one signed-distance field, the
//! marching-cubes skin over it (the case table is worked out, not typed in), the skin as a `Mesh`, and the wire,
//! handles and drag maths of the soft-shapes tool. No DOM.
//!
//! Not ported (they need the page): `softHost`, `addSoftObject`, `startSoft`, `softToMesh`, `softSection` (soft-mc.js) and
//! `SoftEditTool` (soft-tool.js) — see the ledger.

use crate::js;
use crate::jsmath::JsMath;
use crate::mesh_ws::{AttrType, Domain, Mesh, MeshArrays};
use crate::vec::{P3, add, len, mul, norm, sub};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const SOFT_TYPES: [&str; 3] = ["ball", "capsule", "box"];
pub const SOFT_OPS: [&str; 3] = ["add", "carve", "keep"];
pub const MAX_SHAPES: usize = 500;
pub const FINENESS_MIN: f64 = 16.0;
pub const FINENESS_MAX: f64 = 256.0;
pub const FINENESS_STANDARD: f64 = 64.0;
pub const FINENESS_DRAGGING: f64 = 48.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub id: i64,
    pub ty: String,
    pub op: String,
    pub p: P3,
    pub blend: Option<f64>,
    /// box
    pub half: P3,
    pub round: f64,
    pub rot: P3,
    /// ball and capsule
    pub r: f64,
    /// capsule
    pub q: P3,
}
impl Shape {
    pub fn to_json(&self) -> Value {
        let mut o = json!({"id": self.id, "type": self.ty, "op": self.op, "p": self.p, "blend": self.blend});
        if let Some(m) = o.as_object_mut() {
            if self.ty == "box" {
                m.insert("half".into(), json!(self.half));
                m.insert("round".into(), json!(self.round));
                m.insert("rot".into(), json!(self.rot));
            } else {
                m.insert("r".into(), json!(self.r));
                if self.ty == "capsule" {
                    m.insert("q".into(), json!(self.q));
                }
            }
        }
        o
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Soft {
    pub blend: f64,
    pub fineness: f64,
    pub shapes: Vec<Shape>,
}
impl Soft {
    pub fn to_json(&self) -> Value {
        json!({"blend": self.blend, "fineness": self.fineness, "shapes": self.shapes.iter().map(Shape::to_json).collect::<Vec<_>>()})
    }
}

/// `fin(x, lo, hi, d)`.
fn fin(x: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    match x.and_then(Value::as_f64) {
        Some(v) if v.is_finite() => js::max(lo, js::min(hi, v)),
        _ => d,
    }
}
fn fin_n(x: f64, lo: f64, hi: f64) -> f64 {
    js::max(lo, js::min(hi, x))
}
/// `pt(p, d)`: three finite numbers below 1e6 in size, else a copy of `d`.
fn pt(p: Option<&Value>, d: P3) -> P3 {
    let Some(a) = p.and_then(Value::as_array) else { return d };
    if a.len() != 3 {
        return d;
    }
    let mut o = [0.0; 3];
    for (k, x) in a.iter().enumerate() {
        match x.as_f64() {
            Some(f) if f.is_finite() && f.abs() < 1e6 => o[k] = f,
            _ => return d,
        }
    }
    o
}

/// `cleanSoft(x)`: a fresh soft object, or None (untrusted data: every field checked).
pub fn clean_soft(x: &Value) -> Option<Soft> {
    let o = x.as_object()?;
    let list = o.get("shapes")?.as_array()?;
    let mut shapes: Vec<Shape> = vec![];
    let mut seen: Vec<i64> = vec![];
    for s in list.iter().take(MAX_SHAPES) {
        let Some(so) = s.as_object() else { continue };
        let Some(ty) = so.get("type").and_then(Value::as_str).filter(|t| SOFT_TYPES.contains(t)) else { continue };
        let mut id = match so.get("id").and_then(Value::as_f64) {
            Some(v) if js::is_integer(v) && v > 0.0 && v < 1e9 => v as i64,
            _ => 1,
        };
        while seen.contains(&id) {
            id += 1;
        }
        seen.push(id);
        let op = match so.get("op").and_then(Value::as_str) {
            Some(p) if SOFT_OPS.contains(&p) => p,
            _ => "add",
        };
        let blend = match so.get("blend").and_then(Value::as_f64) {
            Some(b) if b.is_finite() => Some(fin_n(b, 0.0, 1e5)),
            _ => None,
        };
        let p = pt(so.get("p"), [0.0; 3]);
        let mut o = Shape { id, ty: ty.into(), op: op.into(), p, blend, half: [0.0; 3], round: 0.0, rot: [0.0; 3], r: 0.0, q: [0.0; 3] };
        if ty == "box" {
            o.half = pt(so.get("half"), [0.5, 0.5, 0.5]).map(|v| fin_n(v, 1e-6, 1e5));
            o.round = fin(so.get("round"), 0.0, js::min(js::min(o.half[0], o.half[1]), o.half[2]), 0.0);
            o.rot = pt(so.get("rot"), [0.0; 3]).map(|v| fin_n(v, -3600.0, 3600.0));
        } else {
            o.r = fin(so.get("r"), 1e-6, 1e5, 0.5);
            if ty == "capsule" {
                o.q = pt(so.get("q"), [o.p[0] + 1.0, o.p[1], o.p[2]]);
            }
        }
        shapes.push(o);
    }
    Some(Soft {
        blend: fin(o.get("blend"), 0.0, 1e5, 0.0),
        fineness: js::round(fin(o.get("fineness"), FINENESS_MIN, FINENESS_MAX, FINENESS_STANDARD)),
        shapes,
    })
}

/// `rotation(rot)`: row-major rotation X then Y then Z, in degrees.
fn rotation(rot: P3) -> [f64; 9] {
    let [a, b, c] = rot.map(|d| (d * std::f64::consts::PI) / 180.0);
    let (ca, sa, cb, sb, cc, sc) = (a.jcos(), a.jsin(), b.jcos(), b.jsin(), c.jcos(), c.jsin());
    [
        cc * cb,
        cc * sb * sa - sc * ca,
        cc * sb * ca + sc * sa,
        sc * cb,
        sc * sb * sa + cc * ca,
        sc * sb * ca - cc * sa,
        -sb,
        cb * sa,
        cb * ca,
    ]
}

/// A shape's distance function (`shapeField(s)`).
#[derive(Clone, Debug)]
pub enum ShapeField {
    Ball { p: P3, r: f64 },
    Capsule { p: P3, d: P3, l: f64, r: f64 },
    Box { p: P3, m: [f64; 9], round: f64, h: P3 },
}
impl ShapeField {
    /// `f(x, y, z)`.
    pub fn eval(&self, x: f64, y: f64, z: f64) -> f64 {
        match self {
            ShapeField::Ball { p, r } => ((x - p[0]) * (x - p[0]) + (y - p[1]) * (y - p[1]) + (z - p[2]) * (z - p[2])).sqrt() - r,
            ShapeField::Capsule { p, d, l, r } => {
                let (ax, ay, az) = (x - p[0], y - p[1], z - p[2]);
                let t = if *l > 0.0 { js::max(0.0, js::min(1.0, (ax * d[0] + ay * d[1] + az * d[2]) / l)) } else { 0.0 };
                let (ex, ey, ez) = (ax - d[0] * t, ay - d[1] * t, az - d[2] * t);
                (ex * ex + ey * ey + ez * ez).sqrt() - r
            }
            ShapeField::Box { p, m, round, h } => {
                let (ax, ay, az) = (x - p[0], y - p[1], z - p[2]);
                let qx = (m[0] * ax + m[3] * ay + m[6] * az).abs() - h[0];
                let qy = (m[1] * ax + m[4] * ay + m[7] * az).abs() - h[1];
                let qz = (m[2] * ax + m[5] * ay + m[8] * az).abs() - h[2];
                let (ox, oy, oz) = (js::max(qx, 0.0), js::max(qy, 0.0), js::max(qz, 0.0));
                (ox * ox + oy * oy + oz * oz).sqrt() + js::min(js::max(js::max(qx, qy), qz), 0.0) - round
            }
        }
    }
}
/// `shapeField(s)`.
pub fn shape_field(s: &Shape) -> ShapeField {
    match s.ty.as_str() {
        "ball" => ShapeField::Ball { p: s.p, r: s.r },
        "capsule" => {
            let d = [s.q[0] - s.p[0], s.q[1] - s.p[1], s.q[2] - s.p[2]];
            ShapeField::Capsule { p: s.p, d, l: d[0] * d[0] + d[1] * d[1] + d[2] * d[2], r: s.r }
        }
        _ => ShapeField::Box {
            p: s.p,
            m: rotation(s.rot),
            round: s.round,
            h: [s.half[0] - s.round, s.half[1] - s.round, s.half[2] - s.round],
        },
    }
}

/// `smoothMin(a, b, k)`.
pub fn smooth_min(a: f64, b: f64, k: f64) -> f64 {
    if !(k > 0.0) {
        return js::min(a, b);
    }
    let h = js::max(k - (a - b).abs(), 0.0) / k;
    js::min(a, b) - h * h * k * 0.25
}
/// `smoothMax(a, b, k)`.
pub fn smooth_max(a: f64, b: f64, k: f64) -> f64 {
    -smooth_min(-a, -b, k)
}

/// `fieldOf(soft)`: the whole distance field.
pub struct Field {
    list: Vec<(ShapeField, bool, bool, f64)>,
}
impl Field {
    /// `f(x, y, z)`.
    pub fn eval(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut v = 1e30;
        for (f, add, carve, k) in &self.list {
            let d = f.eval(x, y, z);
            if *add {
                v = if v == 1e30 { d } else { smooth_min(v, d, *k) };
            } else if v == 1e30 {
                continue;
            } else {
                v = smooth_max(v, if *carve { -d } else { d }, *k);
            }
        }
        v
    }
}
pub fn field_of(soft: &Soft) -> Field {
    Field { list: soft.shapes.iter().map(|s| (shape_field(s), s.op == "add", s.op == "carve", s.blend.unwrap_or(soft.blend))).collect() }
}

/// `boundsOf(soft)`: the box every part of the skin lies in, or None (no shape that adds).
pub fn bounds_of(soft: &Soft) -> Option<([f64; 3], [f64; 3])> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut take = |p: P3, r: P3| {
        for k in 0..3 {
            min[k] = js::min(min[k], p[k] - r[k]);
            max[k] = js::max(max[k], p[k] + r[k]);
        }
    };
    let mut blend = 0.0;
    for s in &soft.shapes {
        if s.op != "add" {
            continue;
        }
        blend = js::max(blend, s.blend.unwrap_or(soft.blend));
        if s.ty == "box" {
            let m = rotation(s.rot);
            take(s.p, [0usize, 1, 2].map(|i| m[i * 3].abs() * s.half[0] + m[i * 3 + 1].abs() * s.half[1] + m[i * 3 + 2].abs() * s.half[2]));
        } else {
            take(s.p, [s.r; 3]);
            if s.ty == "capsule" {
                take(s.q, [s.r; 3]);
            }
        }
    }
    if min[0] == f64::INFINITY {
        return None;
    }
    let pad = blend * 0.75;
    Some((min.map(|v| v - pad), max.map(|v| v + pad)))
}

/// `nextId(soft)`.
pub fn next_id(soft: &Soft) -> i64 {
    soft.shapes.iter().fold(0, |m, s| m.max(s.id)) + 1
}
/// `newShape(type, p, size, id)`: a shape of about `size` (its radius) at p.
pub fn new_shape(ty: &str, p: P3, size: f64, id: i64) -> Shape {
    let mut o =
        Shape { id, ty: ty.into(), op: "add".into(), p, blend: None, half: [0.0; 3], round: 0.0, rot: [0.0; 3], r: 0.0, q: [0.0; 3] };
    if ty == "box" {
        o.half = [size, size, size];
        o.round = size * 0.15;
    } else if ty == "capsule" {
        o.p = [p[0] - size, p[1], p[2]];
        o.q = [p[0] + size, p[1], p[2]];
        o.r = size * 0.5;
    } else {
        o.r = size;
    }
    o
}

/// `niceSize(x)` of soft-mc.js: x rounded to 1, 2, 5 or 10 times a power of ten (1 when x is not positive).
pub fn nice_size(x: f64) -> f64 {
    if !(x > 0.0) {
        return 1.0;
    }
    let p = 10f64.jpow(x.log10().floor());
    let m = x / p;
    (if m < 1.5 {
        1.0
    } else if m < 3.5 {
        2.0
    } else if m < 7.5 {
        5.0
    } else {
        10.0
    }) * p
}

// ----------------------------------------------------------------------------------------------------- mesher.js

/// `EDGES`: [corner a, corner b, axis], a has the axis bit clear.
fn edges_table() -> Vec<[usize; 3]> {
    let mut e = vec![];
    for axis in 0..3 {
        for c in 0..8usize {
            if c & (1 << axis) == 0 {
                e.push([c, c | (1 << axis), axis]);
            }
        }
    }
    e
}
const FACES: [[usize; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];

/// A loop of crossed edges and the corner to fan from (`apex`, or -1 = a middle point).
#[derive(Clone, Debug, PartialEq)]
pub struct CaseLoop {
    pub edges: Vec<usize>,
    pub apex: i32,
}

/// `CASES`: for each of the 256 corner sets (bit = inside), its loops.
pub fn cases() -> Vec<Vec<CaseLoop>> {
    let edges = edges_table();
    let edge_at =
        |a: usize, b: usize| edges.iter().position(|e| (e[0] == a && e[1] == b) || (e[0] == b && e[1] == a)).unwrap_or(usize::MAX);
    let face_edges: Vec<Vec<usize>> = FACES.iter().map(|f| (0..4).map(|i| edge_at(f[i], f[(i + 1) % 4])).collect()).collect();
    let same_face = |a: usize, b: usize| face_edges.iter().any(|f| f.contains(&a) && f.contains(&b));
    (0..256usize)
        .map(|set| {
            let inside = |c: usize| (set >> c) & 1 == 1;
            let mut next: [Option<usize>; 12] = [None; 12];
            let mut order: Vec<usize> = vec![];
            for f in 0..6 {
                let (c, e) = (&FACES[f], &face_edges[f]);
                for i in 0..4 {
                    if !(inside(c[i]) && !inside(c[(i + 1) % 4])) {
                        continue;
                    }
                    let mut j = i;
                    while inside(c[(j + 3) % 4]) {
                        j = (j + 3) % 4;
                    }
                    if next[e[i]].is_none() {
                        order.push(e[i]);
                    }
                    next[e[i]] = Some(e[(j + 3) % 4]);
                }
            }
            let mut loops = vec![];
            loop {
                let Some(start) = order.iter().copied().find(|k| next[*k].is_some()) else { break };
                let mut es = vec![];
                let mut at = start;
                while let Some(n) = next[at] {
                    es.push(at);
                    next[at] = None;
                    at = n;
                }
                let mut apex: i32 = -1;
                let m = es.len() as i64;
                let mut a = 0usize;
                while a < es.len() && apex < 0 {
                    let mut ok = true;
                    let mut k = 2i64;
                    while k < m - 1 {
                        if same_face(es[a], es[(a + k as usize) % es.len()]) {
                            ok = false;
                            break;
                        }
                        k += 1;
                    }
                    if ok {
                        apex = a as i32;
                    }
                    a += 1;
                }
                loops.push(CaseLoop { edges: es, apex });
            }
            loops
        })
        .collect()
}

/// What `meshSoft` returns.
#[derive(Clone, Debug, Default)]
pub struct Skin {
    pub positions: Vec<f64>,
    pub triangles: Vec<u32>,
    pub normals: Vec<f32>,
    pub cell: f64,
    pub samples: usize,
}

struct Mc<'a> {
    f: Field,
    origin: P3,
    h: f64,
    n: [i64; 3],
    nx: i64,
    ny: i64,
    values: HashMap<i64, f64>,
    samples: usize,
    pos: Vec<f64>,
    nor: Vec<f32>,
    tri: Vec<u32>,
    on_edge: HashMap<i64, u32>,
    eps: f64,
    cases: &'a [Vec<CaseLoop>],
    edges: Vec<[usize; 3]>,
}
impl Mc<'_> {
    fn value(&mut self, i: i64, j: i64, k: i64) -> f64 {
        let key = i + self.nx * (j + self.ny * k);
        if let Some(v) = self.values.get(&key) {
            return *v;
        }
        let mut v = self.f.eval(self.origin[0] + i as f64 * self.h, self.origin[1] + j as f64 * self.h, self.origin[2] + k as f64 * self.h);
        self.samples += 1;
        if i == 0 || j == 0 || k == 0 || i == self.n[0] || j == self.n[1] || k == self.n[2] {
            v = js::max(v, self.h * 1e-3);
        }
        if v == 0.0 {
            v = self.h * 1e-9;
        }
        self.values.insert(key, v);
        v
    }
    fn add_point(&mut self, x: f64, y: f64, z: f64) -> u32 {
        let e = self.eps;
        let f = &self.f;
        let (gx, gy, gz) = (
            f.eval(x + e, y, z) - f.eval(x - e, y, z),
            f.eval(x, y + e, z) - f.eval(x, y - e, z),
            f.eval(x, y, z + e) - f.eval(x, y, z - e),
        );
        let l = js::or(js::hypot3(gx, gy, gz), 1.0);
        self.pos.extend_from_slice(&[x, y, z]);
        self.nor.extend_from_slice(&[(gx / l) as f32, (gy / l) as f32, (gz / l) as f32]);
        (self.pos.len() / 3 - 1) as u32
    }
    fn cube(&mut self, i: i64, j: i64, k: i64) {
        let mut v8 = [0.0f64; 8];
        let mut set = 0usize;
        for c in 0..8usize {
            v8[c] = self.value(i + (c & 1) as i64, j + ((c >> 1) & 1) as i64, k + ((c >> 2) & 1) as i64);
            if v8[c] < 0.0 {
                set |= 1 << c;
            }
        }
        if set == 0 || set == 255 {
            return;
        }
        let cases = self.cases;
        let mut ids = [0u32; 12];
        for lp in &cases[set] {
            let m = lp.edges.len();
            for &e in &lp.edges {
                let [a, b, axis] = self.edges[e];
                let x = i + (a & 1) as i64;
                let y = j + ((a >> 1) & 1) as i64;
                let z = k + ((a >> 2) & 1) as i64;
                let key = (x + self.nx * (y + self.ny * z)) * 3 + axis as i64;
                let id = match self.on_edge.get(&key) {
                    Some(&id) => id,
                    None => {
                        let t = js::max(0.001, js::min(0.999, v8[a] / (v8[a] - v8[b])));
                        let mut p =
                            [self.origin[0] + x as f64 * self.h, self.origin[1] + y as f64 * self.h, self.origin[2] + z as f64 * self.h];
                        p[axis] += t * self.h;
                        let id = self.add_point(p[0], p[1], p[2]);
                        self.on_edge.insert(key, id);
                        id
                    }
                };
                ids[e] = id;
            }
            if lp.apex >= 0 {
                let ap = lp.apex as usize;
                let mut t = 1;
                while t + 1 < m {
                    self.tri.extend_from_slice(&[ids[lp.edges[ap]], ids[lp.edges[(ap + t + 1) % m]], ids[lp.edges[(ap + t) % m]]]);
                    t += 1;
                }
            } else {
                let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
                for &e in &lp.edges {
                    x += self.pos[ids[e] as usize * 3];
                    y += self.pos[ids[e] as usize * 3 + 1];
                    z += self.pos[ids[e] as usize * 3 + 2];
                }
                let mid = self.add_point(x / m as f64, y / m as f64, z / m as f64);
                for t in 0..m {
                    self.tri.extend_from_slice(&[mid, ids[lp.edges[(t + 1) % m]], ids[lp.edges[t]]]);
                }
            }
        }
    }
    fn block(&mut self, i0: i64, j0: i64, k0: i64, span: i64) {
        if i0 >= self.n[0] || j0 >= self.n[1] || k0 >= self.n[2] {
            return;
        }
        let c = span / 2;
        let h = self.h;
        let d =
            self.f.eval(self.origin[0] + (i0 + c) as f64 * h, self.origin[1] + (j0 + c) as f64 * h, self.origin[2] + (k0 + c) as f64 * h);
        if d.abs() > c as f64 * h * 3f64.sqrt() * 1.001 + h * 0.01 {
            return;
        }
        if span <= 4 {
            for k in k0..(k0 + span).min(self.n[2]) {
                for j in j0..(j0 + span).min(self.n[1]) {
                    for i in i0..(i0 + span).min(self.n[0]) {
                        self.cube(i, j, k);
                    }
                }
            }
            return;
        }
        for o in 0..8i64 {
            self.block(i0 + (o & 1) * c, j0 + ((o >> 1) & 1) * c, k0 + ((o >> 2) & 1) * c, c);
        }
    }
}

/// `meshSoft(soft, {fineness})`: the skin by marching cubes over the field, sampled only near the surface. `fineness`
/// None = the object's own.
pub fn mesh_soft(soft: &Soft, fineness: Option<f64>) -> Skin {
    let Some((bmin, bmax)) = bounds_of(soft) else { return Skin::default() };
    let fineness = fineness.unwrap_or(soft.fineness);
    let res = js::max(4.0, js::min(FINENESS_MAX, js::or(js::round(fineness), FINENESS_STANDARD)));
    let size = [0usize, 1, 2].map(|k| bmax[k] - bmin[k]);
    let h = js::max(js::max(size[0], size[1]), size[2]) / res;
    if !(h > 0.0) {
        return Skin::default();
    }
    let origin = [0usize, 1, 2].map(|k| bmin[k] - 2.013 * h);
    let n = [0usize, 1, 2].map(|k| (size[k] / h).ceil() as i64 + 5);
    let table = cases();
    let mut mc = Mc {
        f: field_of(soft),
        origin,
        h,
        n,
        nx: n[0] + 1,
        ny: n[1] + 1,
        values: HashMap::new(),
        samples: 0,
        pos: vec![],
        nor: vec![],
        tri: vec![],
        on_edge: HashMap::new(),
        eps: h * 0.01,
        cases: &table,
        edges: edges_table(),
    };
    let mut span = 4i64;
    while span < n[0].max(n[1]).max(n[2]) {
        span *= 2;
    }
    mc.block(0, 0, 0, span);
    Skin { positions: mc.pos, triangles: mc.tri, normals: mc.nor, cell: h, samples: mc.samples }
}

// -------------------------------------------------------------------------------------------------- soft-mesh.js

/// `meshOfSkin(r, {normals})`: the `Mesh` of what `mesh_soft` returned. `normals`: keep the field's normals on the corners.
pub fn mesh_of_skin(r: &Skin, normals: bool) -> Mesh {
    let nf = r.triangles.len() / 3;
    if nf == 0 {
        return Mesh::new();
    }
    let a = MeshArrays {
        nv: r.positions.len() / 3,
        nf,
        p: r.positions.clone(),
        fc: vec![3; nf],
        fi: r.triangles.iter().map(|&x| x as i32).collect(),
        fm: vec![],
        ff: vec![],
        vf: vec![],
        hf: vec![],
        paints: vec![],
        attrs: vec![],
    };
    let Ok(mut mesh) = Mesh::from_arrays(&a) else { return Mesh::new() };
    if normals && mesh.add_attr("normal", Domain::Corner, 3, AttrType::F32, 0.0).is_ok() {
        for h in 0..mesh.nh {
            let v = mesh.half_edge_vertex(h as i32);
            if v < 0 {
                continue;
            }
            let v = v as usize * 3;
            let nv = [r.normals[v], r.normals[v + 1], r.normals[v + 2]].map(f64::from);
            let _ = mesh.set_attr("normal", h as i32, &nv);
        }
    }
    mesh
}
/// `softMesh(soft, {fineness, normals})`: a soft object's skin as a `Mesh`. A zero or missing `fineness` is the object's own.
pub fn soft_mesh(soft: &Soft, fineness: Option<f64>, normals: bool) -> Mesh {
    let f = fineness.filter(|f| js::truthy(*f));
    mesh_of_skin(&mesh_soft(soft, f), normals)
}

// -------------------------------------------------------------------------------------------------- soft-tool.js

/// `axes(rot)`: the box axes of a shape (columns of its rotation, the same order as field.js).
pub fn axes(rot: P3) -> [P3; 3] {
    let [a, b, c] = rot.map(|d| (d * std::f64::consts::PI) / 180.0);
    let (ca, sa, cb, sb, cc, sc) = (a.jcos(), a.jsin(), b.jcos(), b.jsin(), c.jcos(), c.jsin());
    [
        [cc * cb, sc * cb, -sb],
        [cc * sb * sa - sc * ca, sc * sb * sa + cc * ca, cb * sa],
        [cc * sb * ca + sc * sa, sc * sb * ca - cc * sa, cb * ca],
    ]
}

/// `shapeWire(s, out)`: line segments that draw a shape as a wire; appended to `out` (six numbers a segment).
pub fn shape_wire(s: &Shape, out: &mut Vec<f64>) {
    let ring = |out: &mut Vec<f64>, c: P3, r: f64, u: P3, v: P3| {
        let at = |i: f64| {
            add(c, add(mul(u, r * (i * std::f64::consts::PI / 16.0).jcos()), mul(v, r * (i * std::f64::consts::PI / 16.0).jsin())))
        };
        for i in 0..32 {
            out.extend_from_slice(&at(i as f64));
            out.extend_from_slice(&at(i as f64 + 1.0));
        }
    };
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    if s.ty == "ball" {
        ring(out, s.p, s.r, x, y);
        ring(out, s.p, s.r, y, z);
        ring(out, s.p, s.r, x, z);
        return;
    }
    if s.ty == "capsule" {
        let d = sub(s.q, s.p);
        let w = if len(d) > 1e-12 { norm(d) } else { z };
        let u = norm(if w[2].abs() < 0.9 { [w[1], -w[0], 0.0] } else { [0.0, w[2], -w[1]] });
        let v = [w[1] * u[2] - w[2] * u[1], w[2] * u[0] - w[0] * u[2], w[0] * u[1] - w[1] * u[0]];
        ring(out, s.p, s.r, u, v);
        ring(out, s.q, s.r, u, v);
        for n in [u, v, mul(u, -1.0), mul(v, -1.0)] {
            out.extend_from_slice(&add(s.p, mul(n, s.r)));
            out.extend_from_slice(&add(s.q, mul(n, s.r)));
        }
        return;
    }
    let a = axes(s.rot);
    let corner = |i: usize| (0..3).fold(s.p, |p, k| add(p, mul(a[k], (if i & (1 << k) != 0 { 1.0 } else { -1.0 }) * s.half[k])));
    for k in 0..3 {
        for i in 0..8usize {
            if i & (1 << k) == 0 {
                out.extend_from_slice(&corner(i));
                out.extend_from_slice(&corner(i | (1 << k)));
            }
        }
    }
}

/// A shape's handle: `which` is "p", "q" or "size".
#[derive(Clone, Debug, PartialEq)]
pub struct Handle {
    pub id: i64,
    pub which: &'static str,
    pub p: P3,
}
/// `handlesOf(s)`.
pub fn handles_of(s: &Shape) -> Vec<Handle> {
    let mut out = vec![Handle { id: s.id, which: "p", p: s.p }];
    if s.ty == "ball" {
        out.push(Handle { id: s.id, which: "size", p: add(s.p, [s.r, 0.0, 0.0]) });
    } else if s.ty == "capsule" {
        out.push(Handle { id: s.id, which: "q", p: s.q });
        let d = sub(s.q, s.p);
        let w = if len(d) > 1e-12 { norm(d) } else { [0.0, 0.0, 1.0] };
        let u = norm(if w[2].abs() < 0.9 { [w[1], -w[0], 0.0] } else { [0.0, w[2], -w[1]] });
        out.push(Handle { id: s.id, which: "size", p: add(mul(add(s.p, s.q), 0.5), mul(u, s.r)) });
    } else {
        let a = axes(s.rot);
        let p = a.iter().enumerate().fold(s.p, |p, (k, ax)| add(p, mul(*ax, s.half[k])));
        out.push(Handle { id: s.id, which: "size", p });
    }
    out
}
/// `dragShape(s, which, from, to)`: the shape after its `which` handle (or its "body") moved from `from` to `to`.
pub fn drag_shape(s: &Shape, which: &str, from: P3, to: P3) -> Shape {
    let d = sub(to, from);
    let mut o = s.clone();
    if which == "body" {
        o.p = add(s.p, d);
        if s.ty == "capsule" {
            o.q = add(s.q, d);
        }
    } else if which == "p" {
        o.p = add(s.p, d);
    } else if which == "q" {
        o.q = add(s.q, d);
    } else {
        let centre = if s.ty == "capsule" { mul(add(s.p, s.q), 0.5) } else { s.p };
        let k = len(sub(to, centre)) / js::max(1e-9, len(sub(from, centre)));
        if s.ty == "box" {
            o.half = s.half.map(|h| js::max(1e-4, h * k));
            o.round = s.round * k;
        } else {
            o.r = js::max(1e-4, s.r * k);
        }
    }
    o
}

/// The soft-shapes tool's memory of the picked shape per definition (`picked` in soft-tool.js; kept while the page lives).
#[derive(Default, Debug, Clone)]
pub struct PickedShapes(HashMap<i64, i64>);
impl PickedShapes {
    /// `pickedShape(defId)`: the picked shape's id, 0 when none.
    pub fn picked_shape(&self, def_id: i64) -> i64 {
        self.0.get(&def_id).copied().filter(|v| *v != 0).unwrap_or(0)
    }
    /// `pickShape(defId, id)`.
    pub fn pick_shape(&mut self, def_id: i64, id: i64) {
        self.0.insert(def_id, id);
    }
}
