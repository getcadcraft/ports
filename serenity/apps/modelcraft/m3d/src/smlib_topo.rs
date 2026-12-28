//! The plain data the `kernel-smlib` modules of the 0.17.0 release pass around (the topology shape of `bind_topo.cpp`:
//! vertices, edges with a curve record, faces with a surface record and signed loops), the kernel's error and the vector
//! helpers every module of the folder repeats at its head (`add`, `sub`, `mul`, `dot`, `cross`, `len`, `unit`). The records
//! are typed here and read from / written to JSON (`from_json`, `to_json`) in the shape the JavaScript uses, so a record the
//! kernel hands over can be checked against the JavaScript's own.

use serde_json::{Map, Value, json};

use crate::js;
use crate::jsmath::{fd_cos, fd_sin};

pub type V3 = [f64; 3];
pub type V2 = [f64; 2];

pub const TAU: f64 = 2.0 * std::f64::consts::PI;

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// `Math.hypot(a[0], a[1], a[2])`.
pub fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
/// The unit vector as the modules write it: `mul(a, 1 / len(a))` (NaN for a zero vector).
pub fn unit(a: V3) -> V3 {
    mul(a, 1.0 / len(a))
}
/// The unit vector of `sides.js`: a zero vector stays zero.
pub fn unit0(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 { mul(a, 1.0 / l) } else { [0.0, 0.0, 0.0] }
}
pub fn dist(a: V3, b: V3) -> f64 {
    len(sub(a, b))
}
pub fn sin(x: f64) -> f64 {
    fd_sin(x)
}
pub fn cos(x: f64) -> f64 {
    fd_cos(x)
}
/// Any vector perpendicular to `a` (the modules' `perpendicular` / `across`: the cross with an axis not nearly along it).
pub fn perpendicular(a: V3) -> V3 {
    unit(cross(a, if a[0].abs() < 0.6 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }))
}

pub fn v2_sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn v2_add(a: V2, b: V2) -> V2 {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn v2_mul(a: V2, s: f64) -> V2 {
    [a[0] * s, a[1] * s]
}
pub fn v2_dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn v2_crs(a: V2, b: V2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub fn v2_len(a: V2) -> f64 {
    js::hypot2(a[0], a[1])
}

// ------------------------------------------------------------------------------------------------ the kernel's error

/// `KernelError(code, vars)` of `index.js`: a `krn.err.*` code and the variables its words use (a JSON object).
#[derive(Clone, Debug, PartialEq)]
pub struct KernelError {
    pub code: String,
    pub vars: Value,
}

impl KernelError {
    pub fn new(code: &str, vars: Value) -> KernelError {
        KernelError { code: code.to_string(), vars }
    }
    /// `krn.err.args` `{ arg }`.
    pub fn bad(arg: &str) -> KernelError {
        KernelError::new("krn.err.args", json!({ "arg": arg }))
    }
    /// `krn.err.unsupported` `{ cap }`.
    pub fn unsupported(cap: &str) -> KernelError {
        KernelError::new("krn.err.unsupported", json!({ "cap": cap }))
    }
    /// `krn.err.failed` `{ cause, vars }` (what the blend and offset modules raise).
    pub fn failed(cause: &str, vars: Value) -> KernelError {
        KernelError::new("krn.err.failed", json!({ "cause": cause, "vars": vars }))
    }
    /// `e.vars.cause`.
    pub fn cause(&self) -> Option<&str> {
        self.vars.get("cause").and_then(|c| c.as_str())
    }
    /// The errors a way through an offset may fail with and the next way is tried (not `not_ready`, not an engine crash).
    pub fn is_retryable(&self) -> bool {
        self.code != "krn.err.not_ready" && self.cause() != Some("engine_crash")
    }
}

// ------------------------------------------------------------------------------------------------ surfaces and curves

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SKind {
    #[default]
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Nurbs,
    Other,
}

impl SKind {
    pub fn from_name(s: &str) -> SKind {
        match s {
            "plane" => SKind::Plane,
            "cylinder" => SKind::Cylinder,
            "cone" => SKind::Cone,
            "sphere" => SKind::Sphere,
            "torus" => SKind::Torus,
            "nurbs" => SKind::Nurbs,
            _ => SKind::Other,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            SKind::Plane => "plane",
            SKind::Cylinder => "cylinder",
            SKind::Cone => "cone",
            SKind::Sphere => "sphere",
            SKind::Torus => "torus",
            SKind::Nurbs => "nurbs",
            SKind::Other => "other",
        }
    }
}

/// A surface record: plane `{ o, x, y, n }`, cylinder `{ o, x, y, z, r }`, cone `{ …, a }`, sphere, torus `{ …, R, r }` or a
/// rational B-spline `{ du, dv, nu, nv, ku, kv, cps, w }` (flat control points).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surf {
    pub kind: SKind,
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
    /// A plane's own normal (the record may carry none).
    pub n: Option<V3>,
    pub r: f64,
    /// The torus's major radius `R`.
    pub big_r: f64,
    /// The cone's half angle.
    pub a: f64,
    pub du: usize,
    pub dv: usize,
    pub nu: usize,
    pub nv: usize,
    pub ku: Vec<f64>,
    pub kv: Vec<f64>,
    pub cps: Vec<f64>,
    pub w: Vec<f64>,
}

impl Surf {
    pub fn new(kind: SKind) -> Surf {
        Surf { kind, ..Surf::default() }
    }
    pub fn from_json(v: &Value) -> Surf {
        Surf {
            kind: SKind::from_name(v["kind"].as_str().unwrap_or("")),
            o: jv3(&v["o"]),
            x: jv3(&v["x"]),
            y: jv3(&v["y"]),
            z: jv3(&v["z"]),
            n: if v["n"].is_array() { Some(jv3(&v["n"])) } else { None },
            r: jnum(&v["r"]),
            big_r: jnum(&v["R"]),
            a: jnum(&v["a"]),
            du: jnum(&v["du"]) as usize,
            dv: jnum(&v["dv"]) as usize,
            nu: jnum(&v["nu"]) as usize,
            nv: jnum(&v["nv"]) as usize,
            ku: jvec(&v["ku"]),
            kv: jvec(&v["kv"]),
            cps: jvec(&v["cps"]),
            w: jvec(&v["w"]),
        }
    }
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("kind".into(), json!(self.kind.name()));
        if self.kind == SKind::Nurbs {
            m.insert("du".into(), json!(self.du));
            m.insert("dv".into(), json!(self.dv));
            m.insert("nu".into(), json!(self.nu));
            m.insert("nv".into(), json!(self.nv));
            m.insert("ku".into(), json!(self.ku));
            m.insert("kv".into(), json!(self.kv));
            m.insert("cps".into(), json!(self.cps));
            if !self.w.is_empty() {
                m.insert("w".into(), json!(self.w));
            }
            return Value::Object(m);
        }
        m.insert("o".into(), json!(self.o));
        m.insert("x".into(), json!(self.x));
        m.insert("y".into(), json!(self.y));
        if let Some(n) = self.n {
            m.insert("n".into(), json!(n));
        }
        if self.kind != SKind::Plane {
            m.insert("z".into(), json!(self.z));
            m.insert("r".into(), json!(self.r));
        }
        if self.kind == SKind::Cone {
            m.insert("a".into(), json!(self.a));
        }
        if self.kind == SKind::Torus {
            m.insert("R".into(), json!(self.big_r));
        }
        Value::Object(m)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CKind {
    #[default]
    Line,
    Circle,
    Ellipse,
    Nurbs,
    Other,
}

impl CKind {
    pub fn from_name(s: &str) -> CKind {
        match s {
            "line" => CKind::Line,
            "circle" => CKind::Circle,
            "ellipse" => CKind::Ellipse,
            "nurbs" => CKind::Nurbs,
            _ => CKind::Other,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            CKind::Line => "line",
            CKind::Circle => "circle",
            CKind::Ellipse => "ellipse",
            CKind::Nurbs => "nurbs",
            CKind::Other => "other",
        }
    }
}

/// An edge's curve record: line `{ p, d }`, circle / ellipse `{ c, x, y, a, b }`, B-spline `{ degree, knots, cps, w? }`
/// (flat control points) or a seam only given as points `{ pts }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    pub kind: CKind,
    pub p: V3,
    pub d: V3,
    pub c: V3,
    pub x: V3,
    pub y: V3,
    pub a: f64,
    pub b: f64,
    pub degree: usize,
    pub knots: Vec<f64>,
    pub cps: Vec<f64>,
    pub w: Option<Vec<f64>>,
    pub pts: Vec<f64>,
}

impl Curve {
    pub fn line(p: V3, d: V3) -> Curve {
        Curve { kind: CKind::Line, p, d, ..Curve::default() }
    }
    pub fn circle(c: V3, x: V3, y: V3, a: f64, b: f64) -> Curve {
        Curve { kind: CKind::Circle, c, x, y, a, b, ..Curve::default() }
    }
    pub fn from_json(v: &Value) -> Curve {
        Curve {
            kind: CKind::from_name(v["kind"].as_str().unwrap_or("")),
            p: jv3(&v["p"]),
            d: jv3(&v["d"]),
            c: jv3(&v["c"]),
            x: jv3(&v["x"]),
            y: jv3(&v["y"]),
            a: jnum(&v["a"]),
            b: jnum(&v["b"]),
            degree: jnum(&v["degree"]) as usize,
            knots: jvec(&v["knots"]),
            cps: jvec(&v["cps"]),
            w: if v["w"].is_array() { Some(jvec(&v["w"])) } else { None },
            pts: jvec(&v["pts"]),
        }
    }
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("kind".into(), json!(self.kind.name()));
        match self.kind {
            CKind::Line => {
                m.insert("p".into(), json!(self.p));
                m.insert("d".into(), json!(self.d));
            }
            CKind::Circle | CKind::Ellipse => {
                m.insert("c".into(), json!(self.c));
                m.insert("x".into(), json!(self.x));
                m.insert("y".into(), json!(self.y));
                m.insert("a".into(), json!(self.a));
                m.insert("b".into(), json!(self.b));
            }
            CKind::Nurbs => {
                m.insert("degree".into(), json!(self.degree));
                m.insert("knots".into(), json!(self.knots));
                m.insert("cps".into(), json!(self.cps));
                if let Some(w) = &self.w {
                    m.insert("w".into(), json!(w));
                }
            }
            CKind::Other => {
                m.insert("pts".into(), json!(self.pts));
            }
        }
        Value::Object(m)
    }
}

/// An edge of the topology: its curve, the parameter range `t`, its two vertices `v` and (when the kernel gave one) a
/// point `mid` on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edge {
    pub c: Curve,
    pub t: V2,
    pub v: [usize; 2],
    pub mid: Option<V3>,
    /// The faces on either side (the `faces` of a row the engine lists).
    pub faces: Vec<usize>,
}

impl Edge {
    pub fn from_json(v: &Value) -> Edge {
        Edge {
            c: Curve::from_json(&v["c"]),
            t: [jnum(&v["t"][0]), jnum(&v["t"][1])],
            v: [jnum(&v["v"][0]) as usize, jnum(&v["v"][1]) as usize],
            mid: if v["mid"].is_array() { Some(jv3(&v["mid"])) } else { None },
            faces: jvec(&v["faces"]).iter().map(|x| *x as usize).collect(),
        }
    }
    pub fn to_json(&self) -> Value {
        json!({ "c": self.c.to_json(), "t": self.t, "v": self.v })
    }
}

/// A face: name, surface, `out` (+1 when the surface normal points out of the solid, -1 when in), its loops of signed
/// 1-based edge numbers and a point `at` on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    pub name: String,
    pub s: Surf,
    pub out: f64,
    pub loops: Vec<Vec<i64>>,
    pub at: V3,
    /// `sides.js`: a sphere face holding its own top or bottom point strictly inside.
    pub pole_inside: bool,
    /// `sides.js`: a point on the seam of a face that goes all the way round.
    pub seam_at: Option<V3>,
}

impl Face {
    pub fn from_json(v: &Value) -> Face {
        Face {
            name: v["name"].as_str().unwrap_or("").to_string(),
            s: Surf::from_json(&v["s"]),
            out: jnum(&v["out"]),
            loops: v["loops"]
                .as_array()
                .map(|ls| {
                    ls.iter()
                        .map(|l| l.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as i64).collect()).unwrap_or_default())
                        .collect()
                })
                .unwrap_or_default(),
            at: jv3(&v["at"]),
            pole_inside: false,
            seam_at: None,
        }
    }
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "s": self.s.to_json(), "out": self.out, "loops": self.loops })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Topo {
    pub vertices: Vec<V3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
}

impl Topo {
    pub fn from_json(v: &Value) -> Topo {
        Topo {
            vertices: v["vertices"].as_array().map(|a| a.iter().map(jv3).collect()).unwrap_or_default(),
            edges: v["edges"].as_array().map(|a| a.iter().map(Edge::from_json).collect()).unwrap_or_default(),
            faces: v["faces"].as_array().map(|a| a.iter().map(Face::from_json).collect()).unwrap_or_default(),
        }
    }
    pub fn to_json(&self) -> Value {
        json!({
            "vertices": self.vertices,
            "edges": self.edges.iter().map(Edge::to_json).collect::<Vec<_>>(),
            "faces": self.faces.iter().map(Face::to_json).collect::<Vec<_>>(),
        })
    }
}

// ------------------------------------------------------------------------------------------------ JSON readers

pub fn jnum(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
pub fn jv3(v: &Value) -> V3 {
    [jnum(&v[0]), jnum(&v[1]), jnum(&v[2])]
}
pub fn jvec(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(jnum).collect()).unwrap_or_default()
}

/// A sample of a circle: `c + x a cos t + y b sin t`.
pub fn circle_at(c: V3, x: V3, y: V3, a: f64, b: f64, t: f64) -> V3 {
    add(c, add(mul(x, a * cos(t)), mul(y, b * sin(t))))
}

// ------------------------------------------------------------------------------------------------ calls into the engine

/// A solid the engine holds (the JavaScript's `handle`).
pub type Handle = usize;

/// A curve of a tool's or a profile's outline as the engine takes it: a line `a`-`b`, an arc about `c` in the plane of `x` and
/// `y` from angle `t0` to `t1`, or a B-spline (control points as points, optional weights).
#[derive(Clone, Debug, PartialEq)]
pub enum ProfCurve {
    Line { a: V3, b: V3 },
    Arc { c: V3, x: V3, y: V3, r: f64, t0: f64, t1: f64 },
    Nurbs { degree: usize, knots: Vec<f64>, cps: Vec<V3>, w: Vec<f64> },
}

impl ProfCurve {
    pub fn to_json(&self) -> Value {
        match self {
            ProfCurve::Line { a, b } => json!({ "kind": "line", "a": a, "b": b }),
            ProfCurve::Arc { c, x, y, r, t0, t1 } => json!({ "kind": "arc", "c": c, "x": x, "y": y, "r": r, "t0": t0, "t1": t1 }),
            ProfCurve::Nurbs { degree, knots, cps, w } => json!({ "kind": "nurbs", "degree": degree, "knots": knots, "cps": cps, "w": w }),
        }
    }
}
