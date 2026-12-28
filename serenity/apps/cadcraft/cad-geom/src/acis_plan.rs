//! acis-plan.js (CadCraft 0.17.0, sg-2323): the plan-view wireframe of other programs' 3D objects: what a drawing keeps beside
//! its 2D objects (3DSOLID / REGION / BODY, SURFACE objects, polygon / polyface meshes) drawn read-only on the plan as the lines
//! seen from above (the XY projection): the edges between faces, the edges of open faces, and the outline of curved faces that
//! turn from facing up to facing down.
//!
//! An item is a JSON object `{ type, layer, color, acis }` (an ACIS solid or surface) or `{ type: 'POLYLINE_MESH' |
//! 'POLYLINE_PFACE', layer, color, mesh }` (a mesh; vertices flat [x, y, z, ...]).
//!
//! The ACIS reader (`cc-acis`, loaded on first use by `loadReader`) is not part of this crate: [`wire_of`] takes the tessellated
//! bodies from the caller ([`Body`]) for an ACIS item, and answers None when none are given (the JS answers null while the
//! reader is loading). Not ported: `loadReader` / `setReader` / `readerReady` / `onReader` (a lazily loaded module and its
//! listeners; the caller owns its reader), `onAcisChoice` (listeners), the per-item `WeakMap` cache (a pure function here).

use std::collections::{HashMap, HashSet};

use cc_cad::js;
use serde_json::Value;

use crate::geom::Prim;
use crate::jsmath::hypot3;

pub const SURFACE_TYPES: [&str; 7] =
    ["SURFACE", "PLANESURFACE", "EXTRUDEDSURFACE", "LOFTEDSURFACE", "REVOLVEDSURFACE", "SWEPTSURFACE", "NURBSURFACE"];
pub const MESH_TYPES: [&str; 2] = ["POLYLINE_MESH", "POLYLINE_PFACE"];

/// A wireframe: segments `[x1, y1, x2, y2, ...]`, how many, and their box `[x0, y0, x1, y1]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wire {
    pub segs: Vec<f64>,
    pub n: usize,
    pub bbox: Option<[f64; 4]>,
}

/// One tessellated body of the ACIS reader (`readAcis(...).bodies[i]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    /// flat `[x, y, z, ...]`
    pub positions: Vec<f64>,
    /// vertex indices, three per triangle
    pub triangles: Vec<u32>,
    /// the face each triangle belongs to
    pub face_of: Option<Vec<u32>>,
    /// `[x0, y0, z0, x1, y1, z1]`
    pub bbox: Option<[f64; 6]>,
}

/// Segments collected once: duplicates (and the ones that fall to a point) dropped, ends matched within `q`.
struct Segs {
    q: f64,
    pt: HashMap<(u64, u64), f64>,
    have: HashSet<u64>,
    out: Vec<f64>,
}
fn norm0(x: f64) -> u64 {
    (if x == 0.0 { 0.0 } else { x }).to_bits()
}
impl Segs {
    fn new(q: f64) -> Segs {
        Segs { q, pt: HashMap::new(), have: HashSet::new(), out: Vec::new() }
    }
    fn id(&mut self, x: f64, y: f64) -> f64 {
        let k = (norm0(js::round(x / self.q)), norm0(js::round(y / self.q)));
        let n = self.pt.len() as f64;
        *self.pt.entry(k).or_insert(n)
    }
    fn add(&mut self, ax: f64, ay: f64, bx: f64, by: f64) {
        if !(ax.is_finite() && ay.is_finite() && bx.is_finite() && by.is_finite()) {
            return;
        }
        let (a, b) = (self.id(ax, ay), self.id(bx, by));
        if a == b {
            return;
        }
        let k = if a < b { a * 67_108_864.0 + b } else { b * 67_108_864.0 + a };
        if !self.have.insert(k.to_bits()) {
            return;
        }
        self.out.extend([ax, ay, bx, by]);
    }
    fn done(self) -> Wire {
        if self.out.is_empty() {
            return Wire::default();
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in self.out.chunks_exact(2) {
            let (x, y) = (p.first().copied().unwrap_or(f64::NAN), p.get(1).copied().unwrap_or(f64::NAN));
            if x < x0 {
                x0 = x;
            }
            if x > x1 {
                x1 = x;
            }
            if y < y0 {
                y0 = y;
            }
            if y > y1 {
                y1 = y;
            }
        }
        Wire { n: self.out.len() / 4, segs: self.out, bbox: Some([x0, y0, x1, y1]) }
    }
}

fn g(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}

/// `bodiesWire(bodies)`: the plan lines of tessellated bodies: shared edges of different faces, free edges, silhouettes of curved
/// faces.
pub fn bodies_wire(bodies: &[Body]) -> Wire {
    let mut big = 0.0f64;
    for b in bodies {
        if let Some(bx) = &b.bbox {
            big = js::max(big, hypot3(bx[3] - bx[0], bx[4] - bx[1], bx[5] - bx[2]));
        }
    }
    let mut s = Segs::new(js::max(if big == 0.0 || big.is_nan() { 1.0 } else { big } * 1e-9, 1e-12));
    for body in bodies {
        let (p, t) = (&body.positions, &body.triangles);
        let nv = p.len() / 3;
        let nt = t.len() / 3;
        if nv == 0 || nt == 0 {
            continue;
        }
        let (bx, by, bz) = body.bbox.map_or((0.0, 0.0, 0.0), |b| (b[0], b[1], b[2]));
        let diag = body.bbox.map_or(1.0, |b| hypot3(b[3] - bx, b[4] - by, b[5] - bz));
        let q = js::max(if diag == 0.0 || diag.is_nan() { 1.0 } else { diag } * 1e-9, 1e-12);
        // the same corner in several faces' vertices is one point
        let mut canon: Vec<usize> = Vec::with_capacity(nv);
        let mut rep: Vec<usize> = Vec::new();
        let mut seen: HashMap<(u64, u64, u64), usize> = HashMap::new();
        for v in 0..nv {
            let k = (
                norm0(js::round((g(p, 3 * v) - bx) / q)),
                norm0(js::round((g(p, 3 * v + 1) - by) / q)),
                norm0(js::round((g(p, 3 * v + 2) - bz) / q)),
            );
            let c = *seen.entry(k).or_insert_with(|| {
                rep.push(v);
                rep.len() - 1
            });
            canon.push(c);
        }
        let nc = rep.len() as f64;
        // per edge: the first triangle (face, which way it faces), then -1 free / between faces, -2 inside a face, -3 turning inside a face
        let mut order: Vec<f64> = Vec::new();
        let mut edges: HashMap<u64, i64> = HashMap::new();
        let mut touch = |a: usize, b: usize, code: i64| {
            if a == b {
                return;
            }
            let (fa, fb) = (a as f64, b as f64);
            let k = if a < b { fa * nc + fb } else { fb * nc + fa };
            match edges.get(&k.to_bits()).copied() {
                None => {
                    edges.insert(k.to_bits(), code);
                    order.push(k);
                }
                Some(was) if was < 0 => {}
                Some(was) => {
                    let (f1, s1, f2, s2) = ((was >> 2) - 1, (was & 3) - 1, (code >> 2) - 1, (code & 3) - 1);
                    edges.insert(
                        k.to_bits(),
                        if f1 != f2 {
                            -1
                        } else if s1 * s2 < 0 {
                            -3
                        } else {
                            -2
                        },
                    );
                }
            }
        };
        for tri in 0..nt {
            let (i, j, l) = (
                t.get(3 * tri).copied().unwrap_or(0) as usize,
                t.get(3 * tri + 1).copied().unwrap_or(0) as usize,
                t.get(3 * tri + 2).copied().unwrap_or(0) as usize,
            );
            let (ux, uy) = (g(p, 3 * j) - g(p, 3 * i), g(p, 3 * j + 1) - g(p, 3 * i + 1));
            let (vx, vy) = (g(p, 3 * l) - g(p, 3 * i), g(p, 3 * l + 1) - g(p, 3 * i + 1));
            let nz = ux * vy - uy * vx;
            let scale = js::hypot(ux, uy) * js::hypot(vx, vy);
            let sgn: i64 = if nz.abs() > 1e-7 * scale && scale > 0.0 { if nz > 0.0 { 1 } else { -1 } } else { 0 };
            let face = body.face_of.as_ref().map_or(0, |f| f.get(tri).copied().map_or(0, i64::from));
            let code = (face + 1) * 4 + sgn + 1;
            let (a, b, c) = (canon.get(i).copied().unwrap_or(0), canon.get(j).copied().unwrap_or(0), canon.get(l).copied().unwrap_or(0));
            touch(a, b, code);
            touch(b, c, code);
            touch(c, a, code);
        }
        for k in &order {
            if edges.get(&k.to_bits()).copied() == Some(-2) {
                continue;
            }
            let a = (k / nc).floor();
            let b = k - a * nc;
            let (va, vb) = (rep.get(a as usize).copied().unwrap_or(0), rep.get(b as usize).copied().unwrap_or(0));
            s.add(g(p, 3 * va), g(p, 3 * va + 1), g(p, 3 * vb), g(p, 3 * vb + 1));
        }
    }
    s.done()
}

fn to_i32(v: Option<&Value>) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    {
        js::int32(js::to_number_opt(v)) as i32
    }
}

/// `meshWire(mesh, type)`: an M×N polygon mesh or a polyface mesh as plan lines (the mesh as JSON: `vertices` flat `[x, y, z, ...]`,
/// `faces`, `m`, `n`, `flags`; a polyface's invisible edges are not drawn).
pub fn mesh_wire(mesh: &Value, typ: &str) -> Wire {
    let Some(vs) = mesh.get("vertices").and_then(Value::as_array) else { return Wire::default() };
    let v: Vec<f64> = vs.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
    let nv = v.len() / 3;
    let mut big = 0.0f64;
    for i in 0..nv {
        big = js::max(js::max(big, g(&v, 3 * i).abs()), g(&v, 3 * i + 1).abs());
    }
    let mut s = Segs::new(js::max(big * 1e-9, 1e-12));
    let mut seg = |i: f64, j: f64| {
        let n = nv as f64;
        if i >= 0.0 && j >= 0.0 && i < n && j < n {
            let (i, j) = (i as usize, j as usize);
            s.add(g(&v, 3 * i), g(&v, 3 * i + 1), g(&v, 3 * j), g(&v, 3 * j + 1));
        }
    };
    if typ == "POLYLINE_PFACE" {
        for f in mesh.get("faces").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let list = match f.get("indices").filter(|x| js::truthy(Some(x))) {
                Some(l) => l,
                None => f,
            };
            let mut idx: Vec<f64> = Vec::new();
            for x in list.as_array().map_or(&[][..], Vec::as_slice).iter().take(4) {
                if !js::truthy(Some(x)) {
                    break;
                }
                idx.push(js::to_number(x));
            }
            for k in 0..idx.len() {
                let ik = idx.get(k).copied().unwrap_or(f64::NAN);
                if ik < 0.0 {
                    continue;
                }
                seg(ik.abs() - 1.0, idx.get((k + 1) % idx.len()).copied().unwrap_or(f64::NAN).abs() - 1.0);
            }
        }
    } else {
        let (m, n, fl) = (to_i32(mesh.get("m")), to_i32(mesh.get("n")), to_i32(mesh.get("flags")));
        if m < 1 || n < 1 || f64::from(m) * f64::from(n) != nv as f64 {
            return Wire::default();
        }
        let (cm, cn) = (fl & 1 != 0, fl & 32 != 0);
        let (mm, nn) = (f64::from(m), f64::from(n));
        for i in 0..m {
            for j in 0..n {
                let a = f64::from(i) * nn + f64::from(j);
                if j + 1 < n {
                    seg(a, a + 1.0);
                } else if cn && n > 2 {
                    seg(a, f64::from(i) * nn);
                }
                if i + 1 < m {
                    seg(a, a + nn);
                } else if cm && m > 2 {
                    seg(a, f64::from(j));
                }
            }
        }
        let _ = mm;
    }
    s.done()
}

/// `wireOf(item)`: the item's plan lines. `bodies`: what the ACIS reader made of an ACIS item (None: the reader is not here, the
/// answer is None, as the JS answers null while it loads). A mesh item and an item of neither kind need none.
pub fn wire_of(item: &Value, bodies: Option<&[Body]>) -> Option<Wire> {
    if !item.is_object() {
        return None;
    }
    if let Some(mesh) = item.get("mesh").filter(|m| js::truthy(Some(m))) {
        return Some(mesh_wire(mesh, item.get("type").and_then(Value::as_str).unwrap_or("")));
    }
    if js::truthy(item.get("acis")) {
        let bodies = bodies?;
        return Some(if bodies.is_empty() { Wire::default() } else { bodies_wire(bodies) });
    }
    Some(Wire::default())
}

/// `wireBoxPrims(items)`: the boxes of their wireframes as four lines marked `box`, for bounds and picking (geom.js).
pub fn wire_box_prims(wires: &[Option<Wire>]) -> Vec<Prim> {
    let mut out = Vec::new();
    for w in wires {
        let Some(b) = w.as_ref().and_then(|w| w.bbox) else { continue };
        for (x1, y1, x2, y2) in [(b[0], b[1], b[2], b[1]), (b[2], b[1], b[2], b[3]), (b[2], b[3], b[0], b[3]), (b[0], b[3], b[0], b[1])] {
            out.push(Prim { boxed: true, ..Prim::l(x1, y1, x2, y2) });
        }
    }
    out
}

/// `planBoxOf(items)`: the box of all the wireframes, `(minX, minY, maxX, maxY)`.
pub fn plan_box_of(wires: &[Option<Wire>]) -> Option<(f64, f64, f64, f64)> {
    let mut r: Option<(f64, f64, f64, f64)> = None;
    for w in wires {
        let Some(b) = w.as_ref().and_then(|w| w.bbox) else { continue };
        r = Some(match r {
            None => (b[0], b[1], b[2], b[3]),
            Some(c) => (js::min(c.0, b[0]), js::min(c.1, b[1]), js::max(c.2, b[2]), js::max(c.3, b[3])),
        });
    }
    r
}

/// How many of each kind a list holds (the import report).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanCounts {
    pub solids: usize,
    pub surfaces: usize,
    pub meshes: usize,
}

/// `planCounts(items)`.
pub fn plan_counts(items: &[Value]) -> PlanCounts {
    let mut c = PlanCounts::default();
    for s in items {
        let t = s.get("type").and_then(Value::as_str).unwrap_or("");
        if MESH_TYPES.contains(&t) {
            c.meshes += 1;
        } else if SURFACE_TYPES.contains(&t) {
            c.surfaces += 1;
        } else {
            c.solids += 1;
        }
    }
    c
}

/// `acisQuality()`: the choice as readAcis' `quality`.
#[derive(Clone, Debug, PartialEq)]
pub enum AcisQuality {
    Coarse,
    Normal,
    Fine,
    Custom { angle: f64, sag: f64, max_edge: f64 },
}

/// How finely the curved faces of solids are drawn: the person's choice (never written into a drawing).
#[derive(Clone, Debug, PartialEq)]
pub struct AcisChoice {
    pub preset: String,
    pub angle: f64,
    pub sag: f64,
    pub max_edge: f64,
}
impl Default for AcisChoice {
    fn default() -> Self {
        AcisChoice { preset: "normal".into(), angle: 7.5, sag: 0.0, max_edge: 0.0 }
    }
}
impl AcisChoice {
    /// `acisChoice()` as JSON.
    pub fn to_value(&self) -> Value {
        serde_json::json!({"preset": self.preset, "angle": cc_cad::entity::num(self.angle), "sag": cc_cad::entity::num(self.sag), "maxEdge": cc_cad::entity::num(self.max_edge)})
    }
    /// `acisQuality()`.
    pub fn quality(&self) -> AcisQuality {
        match self.preset.as_str() {
            "custom" => AcisQuality::Custom { angle: self.angle, sag: self.sag, max_edge: self.max_edge },
            "coarse" => AcisQuality::Coarse,
            "fine" => AcisQuality::Fine,
            _ => AcisQuality::Normal,
        }
    }
    /// `setAcisChoice(c)`: take the choice (anything at all: bad parts fall back to the standard); true when it changed.
    pub fn set(&mut self, c: Option<&Value>) -> bool {
        let num_of = |k: &str| c.and_then(|c| c.get(k)).map_or(f64::NAN, js::to_number);
        let preset = match c.and_then(|c| c.get("preset")).and_then(Value::as_str) {
            Some(p @ ("coarse" | "normal" | "fine" | "custom")) => p.to_string(),
            _ => "normal".to_string(),
        };
        let a = num_of("angle");
        let sg = num_of("sag");
        let me = num_of("maxEdge");
        let next = AcisChoice {
            preset,
            angle: if a.is_finite() && (0.5..=90.0).contains(&a) { a } else { 7.5 },
            sag: if sg.is_finite() && sg > 0.0 { sg } else { 0.0 },
            max_edge: if me.is_finite() && me > 0.0 { me } else { 0.0 },
        };
        if next == *self {
            return false;
        }
        *self = next;
        true
    }
}
