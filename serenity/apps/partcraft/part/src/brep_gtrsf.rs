//! brep-gtrsf.js (0.17.0): an affine (non-uniform) map of an exact solid, for Scale body. The JS applies it to the shape's
//! BRep text (`BRepToolsWrapper.Write` / `Read` of the OpenCascade build): every TShape is kept, every surface and 3D curve is
//! replaced by its image under the map in the same parameters, so the stored 2D curves stay valid. `affine_text` is the
//! part between the two calls (text to text); handing the text to OpenCascade and reading the result back belongs to the
//! caller. Circles, ellipses, cylinders, cones, spheres and tori become periodic uniform cubic B-splines (interpolating the
//! exact map at 2 pi / n steps, n from the radius so the deviation is at most `DEV`), straight directions degree 1.

use crate::i18n::{F, t};
use crate::js;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The deviation the interpolation may have, in mm.
pub const DEV: f64 = 4e-7;
const N_MIN: f64 = 32.0;
const N_MAX: f64 = 720.0;

type V3 = [f64; 3];
type M12 = [f64; 12];

/// An error with its words (the page's catalog text, or the JS's own internal message).
#[derive(Debug, Clone, PartialEq)]
pub struct GtrsfError(pub String);

type R<T> = Result<T, GtrsfError>;

fn err<T>(m: String) -> R<T> {
    Err(GtrsfError(m))
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn norm(a: V3) -> V3 {
    mul(a, 1.0 / len(a))
}

const ID: M12 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

/// `mulM(a, b)`: 4 x 4 row-major (3 rows used), a after b.
pub fn mul_m(a: &M12, b: &M12) -> M12 {
    let mut r = [0.0; 12];
    for i in 0..3 {
        for j in 0..4 {
            r[i * 4 + j] = a[i * 4] * b[j] + a[i * 4 + 1] * b[4 + j] + a[i * 4 + 2] * b[8 + j] + if j == 3 { a[i * 4 + 3] } else { 0.0 };
        }
    }
    r
}

/// `invM(m)`.
pub fn inv_m(m: &M12) -> M12 {
    let [a, b, c, _, d, e, f, _, g, h, i, _] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    let mut r = [
        (e * i - f * h) / det,
        (c * h - b * i) / det,
        (b * f - c * e) / det,
        0.0,
        (f * g - d * i) / det,
        (a * i - c * g) / det,
        (c * d - a * f) / det,
        0.0,
        (d * h - e * g) / det,
        (b * g - a * h) / det,
        (a * e - b * d) / det,
        0.0,
    ];
    for k in 0..3 {
        r[k * 4 + 3] = -(r[k * 4] * m[3] + r[k * 4 + 1] * m[7] + r[k * 4 + 2] * m[11]);
    }
    r
}

/// `powM(m, p)`: m to the whole power p (negative: of the inverse).
pub fn pow_m(m: &M12, p: f64) -> M12 {
    let mut r = ID;
    let b = if p < 0.0 { inv_m(m) } else { *m };
    let n = p.abs();
    let mut k = 0.0;
    while k < n {
        r = mul_m(&r, &b);
        k += 1.0;
    }
    r
}

fn ap(m: &M12, p: V3) -> V3 {
    [
        m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
        m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
        m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
    ]
}
fn av(m: &M12, v: V3) -> V3 {
    [m[0] * v[0] + m[1] * v[1] + m[2] * v[2], m[4] * v[0] + m[5] * v[1] + m[6] * v[2], m[8] * v[0] + m[9] * v[1] + m[10] * v[2]]
}

fn key(m: &M12) -> String {
    m.iter().map(|v| js::num_str(js::round(v * 1e12) / 1e12)).collect::<Vec<_>>().join(",")
}

fn fmt(v: f64) -> String {
    if v == 0.0 && v.is_sign_negative() { "0".to_string() } else { js::num_str(v) }
}

/// `sigmaMax(m)`: the largest singular value of a 3 x 3 (row-major in a 12-array) by power iteration on mT m.
pub fn sigma_max(m: &M12) -> f64 {
    let mut x: V3 = [1.0, 0.7, 0.3];
    for _ in 0..60 {
        let y = av(m, x);
        let z =
            [m[0] * y[0] + m[4] * y[1] + m[8] * y[2], m[1] * y[0] + m[5] * y[1] + m[9] * y[2], m[2] * y[0] + m[6] * y[1] + m[10] * y[2]];
        x = norm(z);
    }
    len(av(m, x))
}

/// `circleN(rEff)`: the number of poles of the periodic cubic circle for a deviation of `DEV`.
pub fn circle_n(r_eff: f64) -> f64 {
    let h = js::pow(384.0 * DEV / js::max(r_eff, 1e-9), 0.25);
    let n = (2.0 * std::f64::consts::PI / h).ceil();
    js::max(N_MIN, js::min(N_MAX, (n / 4.0).ceil() * 4.0))
}

/// The unit circle for a periodic uniform cubic: `n` poles, pole i at angle (i - 1) h.
pub struct UnitCircle {
    pub n: f64,
    pub cs: Vec<[f64; 2]>,
    pub err: f64,
}

pub fn unit_circle(n: f64) -> UnitCircle {
    let h = 2.0 * std::f64::consts::PI / n;
    let k = 6.0 / (4.0 + 2.0 * js::cos(h));
    let mut cs = Vec::new();
    let mut i = 0.0;
    while i < n {
        let a = (i - 1.0) * h;
        cs.push([k * js::cos(a), k * js::sin(a)]);
        i += 1.0;
    }
    UnitCircle { n, cs, err: js::pow(h, 4.0) / 384.0 }
}

/// A 1-D B-spline structure.
#[derive(Debug, Clone)]
pub struct Dir {
    pub deg: f64,
    pub periodic: bool,
    pub knots: Vec<[f64; 2]>,
    pub n: f64,
}

fn periodic_dir(n: f64) -> Dir {
    let mut knots = Vec::new();
    let mut j = 0.0;
    while j < n + 1.0 {
        knots.push([j * 2.0 * std::f64::consts::PI / n, 1.0]);
        j += 1.0;
    }
    Dir { deg: 3.0, periodic: true, knots, n }
}

fn linear_dir(a: f64, b: f64) -> Dir {
    Dir { deg: 1.0, periodic: false, knots: vec![[a, 2.0], [b, 2.0]], n: 2.0 }
}

// ---------------------------------------------------------------- tokenised geometry records

struct Toks {
    t: Vec<String>,
    i: usize,
}

impl Toks {
    fn new(text: &str) -> Toks {
        Toks { t: text.split(js_ws).filter(|s| !s.is_empty()).map(str::to_string).collect(), i: 0 }
    }
    fn n(&mut self) -> R<f64> {
        let v = self.t.get(self.i);
        self.i += 1;
        match v {
            Some(v) => Ok(js::str_num(v)),
            None => err("short".into()),
        }
    }
    fn pt(&mut self) -> R<V3> {
        let a = self.n()?;
        let b = self.n()?;
        let c = self.n()?;
        Ok([a, b, c])
    }
}

fn js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{000b}' | '\u{000c}' | '\r' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(js_ws)
}

fn words(s: &str) -> Vec<&str> {
    js_trim(s).split(js_ws).filter(|x| !x.is_empty()).collect()
}

/// A curve record of the BRep text.
#[derive(Debug, Clone)]
enum Curve {
    Line { p: V3, d: V3 },
    Circle { p: V3, x: V3, y: V3, r: f64 },
    Ellipse { p: V3, x: V3, y: V3, r1: f64, r2: f64 },
    Parabola,
    Hyperbola,
    Bezier { deg: f64, poles: Vec<V3>, w: Option<Vec<f64>> },
    Bspline { deg: f64, periodic: bool, poles: Vec<V3>, w: Option<Vec<f64>>, knots: Vec<[f64; 2]> },
    Trimmed { basis: Box<Curve> },
    Offset,
}

impl Curve {
    fn type_name(&self) -> &'static str {
        match self {
            Curve::Line { .. } => "line",
            Curve::Circle { .. } => "circle",
            Curve::Ellipse { .. } => "ellipse",
            Curve::Parabola => "parabola",
            Curve::Hyperbola => "hyperbola",
            Curve::Bezier { .. } => "bezier",
            Curve::Bspline { .. } => "bspline",
            Curve::Trimmed { .. } => "trimmed",
            Curve::Offset => "offset",
        }
    }
}

fn read_curve(tk: &mut Toks) -> R<Curve> {
    let ty = tk.n()?;
    if ty == 1.0 {
        return Ok(Curve::Line { p: tk.pt()?, d: tk.pt()? });
    }
    if ty == 2.0 {
        return Ok(Curve::Circle {
            p: tk.pt()?,
            x: {
                tk.pt()?;
                tk.pt()?
            },
            y: tk.pt()?,
            r: tk.n()?,
        });
    }
    read_curve_rest(tk, ty)
}

fn read_curve_rest(tk: &mut Toks, ty: f64) -> R<Curve> {
    Ok(match ty {
        3.0 => Curve::Ellipse {
            p: tk.pt()?,
            x: {
                tk.pt()?;
                tk.pt()?
            },
            y: tk.pt()?,
            r1: tk.n()?,
            r2: tk.n()?,
        },
        4.0 => {
            tk.pt()?;
            tk.pt()?;
            tk.pt()?;
            tk.pt()?;
            tk.n()?;
            Curve::Parabola
        }
        5.0 => {
            tk.pt()?;
            tk.pt()?;
            tk.pt()?;
            tk.pt()?;
            tk.n()?;
            tk.n()?;
            Curve::Hyperbola
        }
        6.0 => {
            let rat = tk.n()?;
            let deg = tk.n()?;
            let mut poles = Vec::new();
            let mut w = Vec::new();
            let mut i = 0.0;
            while i <= deg {
                poles.push(tk.pt()?);
                if nonzero(rat) {
                    w.push(tk.n()?);
                }
                i += 1.0;
            }
            Curve::Bezier { deg, poles, w: if nonzero(rat) { Some(w) } else { None } }
        }
        7.0 => {
            let rat = tk.n()?;
            let per = tk.n()?;
            let deg = tk.n()?;
            let np = tk.n()?;
            let nk = tk.n()?;
            let mut poles = Vec::new();
            let mut w = Vec::new();
            let mut knots = Vec::new();
            let mut i = 0.0;
            while i < np {
                poles.push(tk.pt()?);
                if nonzero(rat) {
                    w.push(tk.n()?);
                }
                i += 1.0;
            }
            let mut i = 0.0;
            while i < nk {
                let k = tk.n()?;
                let m = tk.n()?;
                knots.push([k, m]);
                i += 1.0;
            }
            Curve::Bspline { deg, periodic: nonzero(per), poles, w: if nonzero(rat) { Some(w) } else { None }, knots }
        }
        8.0 => {
            tk.n()?;
            tk.n()?;
            Curve::Trimmed { basis: Box::new(read_curve(tk)?) }
        }
        9.0 => {
            tk.n()?;
            tk.pt()?;
            read_curve(tk)?;
            Curve::Offset
        }
        other => return err(format!("curve type {}", js::num_str(other))),
    })
}

fn nonzero(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

#[derive(Debug, Clone)]
struct Axes {
    p: V3,
    n: V3,
    x: V3,
    y: V3,
}

#[derive(Debug, Clone)]
enum Surface {
    Plane(Axes),
    Cylinder(Axes, f64),
    Cone(Axes, f64, f64),
    Sphere(Axes, f64),
    Torus(Axes, f64, f64),
    Extrusion { d: V3, basis: Curve },
    Revolution { p: V3, d: V3, basis: Curve },
    Bezsurf { ud: f64, vd: f64, poles: Vec<Vec<V3>>, w: Option<Vec<Vec<f64>>> },
    Bsurf { up: bool, vp: bool, ud: f64, vd: f64, poles: Vec<Vec<V3>>, w: Option<Vec<Vec<f64>>>, uk: Vec<[f64; 2]>, vk: Vec<[f64; 2]> },
    Rtrimmed { basis: Box<Surface> },
    Offset,
}

impl Surface {
    fn type_name(&self) -> &'static str {
        match self {
            Surface::Plane(_) => "plane",
            Surface::Cylinder(..) => "cylinder",
            Surface::Cone(..) => "cone",
            Surface::Sphere(..) => "sphere",
            Surface::Torus(..) => "torus",
            Surface::Extrusion { .. } => "extrusion",
            Surface::Revolution { .. } => "revolution",
            Surface::Bezsurf { .. } => "bezsurf",
            Surface::Bsurf { .. } => "bsurf",
            Surface::Rtrimmed { .. } => "rtrimmed",
            Surface::Offset => "offset",
        }
    }
}

fn read_axes(tk: &mut Toks) -> R<Axes> {
    Ok(Axes { p: tk.pt()?, n: tk.pt()?, x: tk.pt()?, y: tk.pt()? })
}

fn read_surface(tk: &mut Toks) -> R<Surface> {
    let ty = tk.n()?;
    Ok(match ty {
        1.0 => Surface::Plane(read_axes(tk)?),
        2.0 => {
            let a = read_axes(tk)?;
            Surface::Cylinder(a, tk.n()?)
        }
        3.0 => {
            let a = read_axes(tk)?;
            let r = tk.n()?;
            Surface::Cone(a, r, tk.n()?)
        }
        4.0 => {
            let a = read_axes(tk)?;
            Surface::Sphere(a, tk.n()?)
        }
        5.0 => {
            let a = read_axes(tk)?;
            let r1 = tk.n()?;
            Surface::Torus(a, r1, tk.n()?)
        }
        6.0 => {
            let d = tk.pt()?;
            Surface::Extrusion { d, basis: read_curve(tk)? }
        }
        7.0 => {
            let p = tk.pt()?;
            let d = tk.pt()?;
            Surface::Revolution { p, d, basis: read_curve(tk)? }
        }
        8.0 => {
            let ur = tk.n()?;
            let vr = tk.n()?;
            let ud = tk.n()?;
            let vd = tk.n()?;
            let rat = nonzero(ur) || nonzero(vr);
            let mut poles = Vec::new();
            let mut w = Vec::new();
            let mut i = 0.0;
            while i <= ud {
                let mut row = Vec::new();
                let mut wr = Vec::new();
                let mut j = 0.0;
                while j <= vd {
                    row.push(tk.pt()?);
                    if rat {
                        wr.push(tk.n()?);
                    }
                    j += 1.0;
                }
                poles.push(row);
                w.push(wr);
                i += 1.0;
            }
            Surface::Bezsurf { ud, vd, poles, w: if rat { Some(w) } else { None } }
        }
        9.0 => {
            let ur = tk.n()?;
            let vr = tk.n()?;
            let up = tk.n()?;
            let vp = tk.n()?;
            let ud = tk.n()?;
            let vd = tk.n()?;
            let nu = tk.n()?;
            let nv = tk.n()?;
            let nuk = tk.n()?;
            let nvk = tk.n()?;
            let rat = nonzero(ur) || nonzero(vr);
            let mut poles = Vec::new();
            let mut w = Vec::new();
            let mut i = 0.0;
            while i < nu {
                let mut row = Vec::new();
                let mut wr = Vec::new();
                let mut j = 0.0;
                while j < nv {
                    row.push(tk.pt()?);
                    if rat {
                        wr.push(tk.n()?);
                    }
                    j += 1.0;
                }
                poles.push(row);
                w.push(wr);
                i += 1.0;
            }
            let mut uk = Vec::new();
            let mut vk = Vec::new();
            let mut i = 0.0;
            while i < nuk {
                let k = tk.n()?;
                let m = tk.n()?;
                uk.push([k, m]);
                i += 1.0;
            }
            let mut i = 0.0;
            while i < nvk {
                let k = tk.n()?;
                let m = tk.n()?;
                vk.push([k, m]);
                i += 1.0;
            }
            Surface::Bsurf { up: nonzero(up), vp: nonzero(vp), ud, vd, poles, w: if rat { Some(w) } else { None }, uk, vk }
        }
        10.0 => {
            tk.n()?;
            tk.n()?;
            tk.n()?;
            tk.n()?;
            Surface::Rtrimmed { basis: Box::new(read_surface(tk)?) }
        }
        11.0 => {
            tk.n()?;
            read_surface(tk)?;
            Surface::Offset
        }
        other => return err(format!("surface type {}", js::num_str(other))),
    })
}

// ---------------------------------------------------------------- writing B-spline records

fn pt_text(p: V3) -> String {
    p.iter().map(|v| fmt(*v)).collect::<Vec<_>>().join(" ")
}

/// A B-spline curve to write: `{ deg, periodic, poles, w, knots }`.
struct CurveRec {
    deg: f64,
    periodic: bool,
    poles: Vec<V3>,
    w: Option<Vec<f64>>,
    knots: Vec<[f64; 2]>,
}

fn knots_text(k: &[[f64; 2]], sep: &str) -> String {
    k.iter().map(|[k, m]| format!("{} {}", fmt(*k), js::num_str(*m))).collect::<Vec<_>>().join(sep)
}

fn curve_record(c: &CurveRec) -> String {
    let rat = c.w.is_some();
    let head = format!("7 {} {} {} {} {}", u8::from(rat), u8::from(c.periodic), js::num_str(c.deg), c.poles.len(), c.knots.len());
    let ps: Vec<String> = c
        .poles
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut s = pt_text(*p);
            if let Some(w) = &c.w {
                s.push(' ');
                s.push_str(&w.get(i).map(|x| fmt(*x)).unwrap_or_else(|| "undefined".into()));
            }
            s
        })
        .collect();
    format!("{} {}\n {}\n", head, ps.join("  "), knots_text(&c.knots, "  "))
}

struct SurfRec {
    u: Dir,
    v: Dir,
    poles: Vec<Vec<V3>>,
    w: Option<Vec<Vec<f64>>>,
}

fn surf_record(s: &SurfRec) -> String {
    let rat = s.w.is_some();
    let head = format!(
        "9 {} {} {} {} {} {} {} {} {} {}",
        u8::from(rat),
        u8::from(rat),
        u8::from(s.u.periodic),
        u8::from(s.v.periodic),
        js::num_str(s.u.deg),
        js::num_str(s.v.deg),
        s.poles.len(),
        s.poles.first().map(Vec::len).unwrap_or(0),
        s.u.knots.len(),
        s.v.knots.len()
    );
    let mut lines = vec![head];
    for (i, row) in s.poles.iter().enumerate() {
        lines.push(
            row.iter()
                .enumerate()
                .map(|(j, p)| {
                    let mut x = pt_text(*p);
                    if let Some(w) = &s.w {
                        x.push(' ');
                        x.push_str(&w.get(i).and_then(|r| r.get(j)).map(|x| fmt(*x)).unwrap_or_else(|| "undefined".into()));
                    }
                    x
                })
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    lines.push(knots_text(&s.u.knots, " "));
    lines.push(knots_text(&s.v.knots, " "));
    format!("{}\n", lines.join("\n"))
}

// ---------------------------------------------------------------- the map of one curve / surface in its parameters

/// What a straight direction's parameter range may need besides the box.
#[derive(Clone, Copy, Default)]
struct Extra {
    revolve: Option<V3>,
    spread: Option<f64>,
}

#[derive(Clone, Copy)]
struct Range {
    centre: V3,
    diag: f64,
}

impl Range {
    fn call(&self, d: V3, o: V3, extra: Extra) -> [f64; 2] {
        let l = len(d);
        let t0 = dot(sub(self.centre, o), d) / (l * l);
        let mut dd = self.diag;
        if let Some(r) = extra.revolve {
            dd = self.diag + 2.0 * len(sub(self.centre, r));
        }
        if let Some(sp) = extra.spread {
            dd = 2.0 * self.diag + sp;
        }
        dd /= l;
        [t0 - 1.02 * dd - 1.0, t0 + 1.02 * dd + 1.0]
    }
}

fn map_curve(c: &Curve, tm: &M12, range: &Range) -> R<(CurveRec, f64)> {
    let s = sigma_max(tm);
    match c {
        Curve::Line { p, d } => {
            let [a, b] = range.call(*d, *p, Extra::default());
            Ok((
                CurveRec {
                    deg: 1.0,
                    periodic: false,
                    poles: vec![ap(tm, add(*p, mul(*d, a))), ap(tm, add(*p, mul(*d, b)))],
                    w: None,
                    knots: vec![[a, 2.0], [b, 2.0]],
                },
                0.0,
            ))
        }
        Curve::Circle { p, x, y, r } => circle_curve(*p, *x, *y, *r, *r, tm, s),
        Curve::Ellipse { p, x, y, r1, r2 } => circle_curve(*p, *x, *y, *r1, *r2, tm, s),
        Curve::Bezier { deg, poles, w } => Ok((
            CurveRec {
                deg: *deg,
                periodic: false,
                poles: poles.iter().map(|p| ap(tm, *p)).collect(),
                w: w.clone(),
                knots: vec![[0.0, deg + 1.0], [1.0, deg + 1.0]],
            },
            0.0,
        )),
        Curve::Bspline { deg, periodic, poles, w, knots } => Ok((
            CurveRec {
                deg: *deg,
                periodic: *periodic,
                poles: poles.iter().map(|p| ap(tm, *p)).collect(),
                w: w.clone(),
                knots: knots.clone(),
            },
            0.0,
        )),
        Curve::Trimmed { basis } => map_curve(basis, tm, range),
        other => err(format!("a {} curve", other.type_name())),
    }
}

fn circle_curve(p: V3, x: V3, y: V3, r1: f64, r2: f64, tm: &M12, s: f64) -> R<(CurveRec, f64)> {
    let u = unit_circle(circle_n(js::max(r1, r2) * s));
    let poles = u.cs.iter().map(|[cx, cy]| ap(tm, add(p, add(mul(x, r1 * cx), mul(y, r2 * cy))))).collect();
    Ok((CurveRec { deg: 3.0, periodic: true, poles, w: None, knots: periodic_dir(u.n).knots }, u.err * js::max(r1, r2) * s))
}

/// A curve's 1-D structure in local coordinates (for surfaces built from it).
struct CurveDir {
    dir: Option<Dir>,
    poles: Vec<V3>,
    w: Option<Vec<f64>>,
    circ: f64,
    make: Option<(V3, V3, V3, f64, f64)>,
}

fn curve_dir(c: &Curve, range: &dyn Fn(V3, V3) -> [f64; 2]) -> R<CurveDir> {
    match c {
        Curve::Line { p, d } => {
            let [a, b] = range(*d, *p);
            Ok(CurveDir {
                dir: Some(linear_dir(a, b)),
                poles: vec![add(*p, mul(*d, a)), add(*p, mul(*d, b))],
                w: None,
                circ: 0.0,
                make: None,
            })
        }
        Curve::Circle { p, x, y, r } => Ok(CurveDir { dir: None, poles: vec![], w: None, circ: *r, make: Some((*p, *x, *y, *r, *r)) }),
        Curve::Ellipse { p, x, y, r1, r2 } => {
            Ok(CurveDir { dir: None, poles: vec![], w: None, circ: js::max(*r1, *r2), make: Some((*p, *x, *y, *r1, *r2)) })
        }
        Curve::Bezier { deg, poles, w } => Ok(CurveDir {
            dir: Some(Dir { deg: *deg, periodic: false, knots: vec![[0.0, deg + 1.0], [1.0, deg + 1.0]], n: 0.0 }),
            poles: poles.clone(),
            w: w.clone(),
            circ: 0.0,
            make: None,
        }),
        Curve::Bspline { deg, periodic, poles, w, knots } => Ok(CurveDir {
            dir: Some(Dir { deg: *deg, periodic: *periodic, knots: knots.clone(), n: 0.0 }),
            poles: poles.clone(),
            w: w.clone(),
            circ: 0.0,
            make: None,
        }),
        Curve::Trimmed { basis } => curve_dir(basis, range),
        other => err(format!("a {} curve", other.type_name())),
    }
}

/// `resolveDir(cd, s)`: the structure with the circle made at the number of poles the scale needs; and its error.
fn resolve_dir(cd: CurveDir, s: f64) -> (Dir, Vec<V3>, Option<Vec<f64>>, f64) {
    match cd.make {
        Some((p, x, y, r1, r2)) => {
            let u = unit_circle(circle_n(cd.circ * s));
            let poles = u.cs.iter().map(|[cx, cy]| add(p, add(mul(x, r1 * cx), mul(y, r2 * cy)))).collect();
            (periodic_dir(u.n), poles, None, u.err * js::max(r1, r2))
        }
        None => (cd.dir.unwrap_or(linear_dir(0.0, 1.0)), cd.poles, cd.w, 0.0),
    }
}

enum Mapped {
    Plane { p: V3, n: V3, x: V3, y: V3 },
    Rec(SurfRec),
}

fn tensor(tm: &M12, udir: Dir, vdir: Dir, f: &dyn Fn(usize, usize) -> V3, w: Option<Vec<Vec<f64>>>) -> SurfRec {
    let nu = udir.n.max(0.0) as usize;
    let nv = vdir.n.max(0.0) as usize;
    let poles = (0..nu).map(|i| (0..nv).map(|j| ap(tm, f(i, j))).collect()).collect();
    SurfRec { u: udir, v: vdir, poles, w }
}

fn with_n(mut d: Dir, n: f64) -> Dir {
    d.n = n;
    d
}

fn map_surface(sf: &Surface, tm: &M12, range: &Range) -> R<(Mapped, f64)> {
    let s = sigma_max(tm);
    match sf {
        Surface::Plane(a) => {
            let sg = js::sign(dot(cross(a.x, a.y), a.n));
            let hand = if nonzero(sg) { sg } else { 1.0 };
            let x = norm(av(tm, a.x));
            let z = norm(cross(av(tm, a.x), av(tm, a.y)));
            let y = cross(z, x);
            Ok((Mapped::Plane { p: ap(tm, a.p), n: mul(z, hand), x, y }, 0.0))
        }
        Surface::Rtrimmed { basis } => map_surface(basis, tm, range),
        Surface::Bezsurf { ud, vd, poles, w } => {
            let dir = |d: f64| Dir { deg: d, periodic: false, knots: vec![[0.0, d + 1.0], [1.0, d + 1.0]], n: 0.0 };
            Ok((
                Mapped::Rec(SurfRec {
                    u: dir(*ud),
                    v: dir(*vd),
                    poles: poles.iter().map(|r| r.iter().map(|p| ap(tm, *p)).collect()).collect(),
                    w: w.clone(),
                }),
                0.0,
            ))
        }
        Surface::Bsurf { up, vp, ud, vd, poles, w, uk, vk } => Ok((
            Mapped::Rec(SurfRec {
                u: Dir { deg: *ud, periodic: *up, knots: uk.clone(), n: 0.0 },
                v: Dir { deg: *vd, periodic: *vp, knots: vk.clone(), n: 0.0 },
                poles: poles.iter().map(|r| r.iter().map(|p| ap(tm, *p)).collect()).collect(),
                w: w.clone(),
            }),
            0.0,
        )),
        Surface::Cylinder(a, r) => cyl_cone(a, *r, 0.0, 1.0, tm, range, s),
        Surface::Cone(a, r, ang) => cyl_cone(a, *r, js::sin(*ang), js::cos(*ang), tm, range, s),
        Surface::Sphere(a, r) => sph_tor(a, 0.0, *r, tm, s),
        Surface::Torus(a, r1, r2) => sph_tor(a, *r1, *r2, tm, s),
        Surface::Extrusion { d, basis } => {
            let cd = curve_dir(basis, &|dd, o| range.call(dd, o, Extra::default()))?;
            let (dir, poles, w, e) = resolve_dir(cd, s);
            let p0 = poles.first().copied().unwrap_or([f64::NAN; 3]);
            let spread = poles.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, len(sub(*q, p0))));
            let [a, b] = range.call(*d, p0, Extra { revolve: None, spread: Some(spread) });
            let vs = [a, b];
            let n_poles = poles.len();
            let rec = tensor(
                tm,
                with_n(dir, n_poles as f64),
                with_n(linear_dir(a, b), 2.0),
                &|i, j| add(poles.get(i).copied().unwrap_or([f64::NAN; 3]), mul(*d, vs.get(j).copied().unwrap_or(f64::NAN))),
                w.as_ref().map(|w| w.iter().map(|x| vec![*x, *x]).collect()),
            );
            Ok((Mapped::Rec(rec), e * s))
        }
        Surface::Revolution { p, d, basis } => {
            let dd = norm(*d);
            let pp = *p;
            let cd = curve_dir(basis, &|dir, o| range.call(dir, o, Extra { revolve: Some(pp), spread: None }))?;
            let (dir, poles, w, e) = resolve_dir(cd, s);
            let rmax = poles.iter().fold(1e-9, |m, q| js::max(m, len(sub(sub(*q, pp), mul(dd, dot(sub(*q, pp), dd))))));
            let u = unit_circle(circle_n(rmax * s));
            let rot = |q: V3, c: f64, sn: f64| {
                let wv = sub(q, pp);
                let along = mul(dd, dot(wv, dd));
                let rad = sub(wv, along);
                let perp = cross(dd, rad);
                add(pp, add(along, add(mul(rad, c), mul(perp, sn))))
            };
            let n_poles = poles.len();
            let un = u.n;
            let rec = tensor(
                tm,
                with_n(periodic_dir(un), un),
                with_n(dir, n_poles as f64),
                &|i, j| {
                    let cs = u.cs.get(i).copied().unwrap_or([f64::NAN; 2]);
                    rot(poles.get(j).copied().unwrap_or([f64::NAN; 3]), cs[0], cs[1])
                },
                w.as_ref().map(|w| (0..(un.max(0.0) as usize)).map(|_| w.clone()).collect()),
            );
            Ok((Mapped::Rec(rec), (u.err * rmax + e) * s))
        }
        other => err(format!("a {} surface", other.type_name())),
    }
}

fn cyl_cone(a: &Axes, r: f64, sa: f64, ca: f64, tm: &M12, range: &Range, s: f64) -> R<(Mapped, f64)> {
    let (o, x, y, z) = (a.p, a.x, a.y, a.n);
    let [lo, hi] = range.call(mul(z, ca), o, Extra::default());
    let rmax = js::max((r + lo * sa).abs(), (r + hi * sa).abs());
    let u = unit_circle(circle_n(rmax * s));
    let vs = [lo, hi];
    let un = u.n;
    let rec = tensor(
        tm,
        with_n(periodic_dir(un), un),
        with_n(linear_dir(lo, hi), 2.0),
        &|i, j| {
            let c = u.cs.get(i).copied().unwrap_or([f64::NAN; 2]);
            let ring = add(mul(x, c[0]), mul(y, c[1]));
            let v = vs.get(j).copied().unwrap_or(f64::NAN);
            add(o, add(mul(ring, r + v * sa), mul(z, v * ca)))
        },
        None,
    );
    Ok((Mapped::Rec(rec), u.err * rmax * s))
}

fn sph_tor(a: &Axes, r1: f64, r2: f64, tm: &M12, s: f64) -> R<(Mapped, f64)> {
    let (o, x, y, z) = (a.p, a.x, a.y, a.n);
    let u = unit_circle(circle_n((r1 + r2) * s));
    let w = unit_circle(circle_n(r2 * s));
    let (un, wn) = (u.n, w.n);
    let rec = tensor(
        tm,
        with_n(periodic_dir(un), un),
        with_n(periodic_dir(wn), wn),
        &|i, j| {
            let c = u.cs.get(i).copied().unwrap_or([f64::NAN; 2]);
            let d = w.cs.get(j).copied().unwrap_or([f64::NAN; 2]);
            let ring = add(mul(x, c[0]), mul(y, c[1]));
            add(o, add(mul(ring, r1 + r2 * d[0]), mul(z, r2 * d[1])))
        },
        None,
    );
    Ok((Mapped::Rec(rec), (u.err * (r1 + r2) + w.err * r2) * s * 1.5))
}

// ---------------------------------------------------------------- the shape text

struct Node {
    ty: String,
    geo: Vec<String>,
    flags: String,
    children: Vec<(char, f64, f64)>,
}

struct OutNode {
    ty: String,
    geo: Vec<String>,
    flags: String,
    kids: Vec<(char, usize)>,
}

/// The affine map: `m` the 3 x 3 rows, `t` the translation.
#[derive(Debug, Clone, Copy)]
pub struct Affine {
    pub m: [[f64; 3]; 3],
    pub t: V3,
}

/// The solid's bounding box in the file's coordinates.
#[derive(Debug, Clone, Copy)]
pub struct Bbox {
    pub min: V3,
    pub max: V3,
}

#[derive(Debug, Clone)]
pub struct Mapped3 {
    pub text: String,
    pub deviation: f64,
    pub approximated: f64,
}

fn tk(t: &[&str], i: usize) -> String {
    t.get(i).copied().unwrap_or("undefined").to_string()
}

fn num_of(t: &[&str], i: usize) -> f64 {
    match t.get(i) {
        Some(s) => js::str_num(s),
        None => f64::NAN,
    }
}

fn bad_text() -> GtrsfError {
    GtrsfError("a malformed shape text".to_string())
}

/// `affineShape` without OpenCascade: the shape's BRep text mapped by `a`, as the text to read back. `bbox` is the solid's
/// box (the straight directions cover it).
pub fn affine_text(text: &str, a: &Affine, bbox: &Bbox) -> R<Mapped3> {
    let g: M12 =
        [a.m[0][0], a.m[0][1], a.m[0][2], a.t[0], a.m[1][0], a.m[1][1], a.m[1][2], a.t[1], a.m[2][0], a.m[2][1], a.m[2][2], a.t[2]];
    let det = g[0] * (g[5] * g[10] - g[6] * g[9]) - g[1] * (g[4] * g[10] - g[6] * g[8]) + g[2] * (g[4] * g[9] - g[5] * g[8]);
    if det.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return err(t("model.brep_gtrsf.handedness", &[]));
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let find = |name: &str| lines.iter().position(|l| l.starts_with(&format!("{name} ")));
    let (Some(a_loc), Some(a_c2), Some(a_c3), Some(a_p3), Some(_a_pt), Some(a_s), Some(a_tri), Some(a_sh)) = (
        find("Locations"),
        find("Curve2ds"),
        find("Curves"),
        find("Polygon3D"),
        find("PolygonOnTriangulations"),
        find("Surfaces"),
        find("Triangulations"),
        find("TShapes"),
    ) else {
        return err(t("model.brep_gtrsf.unknown_section", &[]));
    };
    let count = |i: usize| -> f64 { lines.get(i).and_then(|l| l.split(js_ws).nth(1)).map(js::str_num).unwrap_or(f64::NAN) };
    let slice = |a: usize, b: usize| -> String { lines.get(a..b.max(a)).map(|s| s.join("\n")).unwrap_or_default() };
    let header = lines[..a_loc].join("\n");
    // locations
    let mut locs: Vec<M12> = vec![ID];
    {
        let mut tkn = Toks::new(&slice(a_loc + 1, a_c2));
        let n = count(a_loc);
        let mut k = 0.0;
        while k < n {
            let typ = tkn.n()?;
            if typ == 1.0 {
                let mut m = [0.0; 12];
                for s in m.iter_mut() {
                    *s = tkn.n()?;
                }
                locs.push(m);
            } else {
                let mut l = ID;
                let mut l1 = tkn.n()?;
                while l1 != 0.0 {
                    let p = tkn.n()?;
                    let Some(base) = (if l1 >= 0.0 { locs.get(l1 as usize) } else { None }) else { return Err(bad_text()) };
                    l = mul_m(&pow_m(base, p), &l);
                    l1 = tkn.n()?;
                }
                locs.push(l);
            }
            k += 1.0;
        }
    }
    let c2_text = lines.get(a_c2..a_c3).map(|s| s.join("\n")).unwrap_or_default();
    let mut curves: Vec<Option<Curve>> = vec![None];
    {
        let mut tkn = Toks::new(&slice(a_c3 + 1, a_p3));
        let n = count(a_c3);
        let mut i = 0.0;
        while i < n {
            curves.push(Some(read_curve(&mut tkn)?));
            i += 1.0;
        }
    }
    let mut surfs: Vec<Option<Surface>> = vec![None];
    {
        let mut tkn = Toks::new(&slice(a_s + 1, a_tri));
        let n = count(a_s);
        let mut i = 0.0;
        while i < n {
            surfs.push(Some(read_surface(&mut tkn)?));
            i += 1.0;
        }
    }
    // TShapes: line based
    let mut nodes: Vec<Node> = Vec::new();
    let l: Vec<&str> = lines.get(a_sh + 1..).map(<[&str]>::to_vec).unwrap_or_default();
    let mut i = 0usize;
    let n_nodes = count(a_sh);
    while (nodes.len() as f64) < n_nodes {
        while i < l.len() && js_trim(l[i]).is_empty() {
            i += 1;
        }
        let ty = js_trim(l.get(i).ok_or_else(bad_text)?).to_string();
        i += 1;
        let mut geo = Vec::new();
        while !js_trim(l.get(i).ok_or_else(bad_text)?).is_empty() {
            geo.push(l[i].to_string());
            i += 1;
        }
        i += 1;
        let flags = js_trim(l.get(i).ok_or_else(bad_text)?).to_string();
        i += 1;
        let mut kids: Vec<&str> = Vec::new();
        let mut done = false;
        while !done {
            let line = l.get(i).ok_or_else(bad_text)?;
            i += 1;
            for tok in words(line) {
                if tok == "*" {
                    done = true;
                    break;
                }
                kids.push(tok);
            }
        }
        let mut children = Vec::new();
        let mut k = 0;
        while k < kids.len() {
            let o = kids[k].chars().next().unwrap_or('+');
            let idx = js::str_num(kids[k].get(o.len_utf8()..).unwrap_or(""));
            let loc = kids.get(k + 1).map(|s| js::str_num(s)).unwrap_or(f64::NAN);
            children.push((o, idx, loc));
            k += 2;
        }
        nodes.push(Node { ty, geo, flags, children });
    }
    let rest_joined = l.get(i..).map(|s| s.join(" ")).unwrap_or_default();
    let rest = words(&rest_joined);
    let r0 = rest.first().ok_or_else(bad_text)?;
    let root_o = r0.chars().next().unwrap_or('+');
    let root_idx = js::str_num(r0.get(root_o.len_utf8()..).unwrap_or(""));
    let root_loc = match rest.get(1) {
        Some(s) => {
            let v = js::str_num(s);
            if nonzero(v) { v } else { 0.0 }
        }
        None => 0.0,
    };
    let n_all = nodes.len();
    let node_at = |idx: f64| -> R<&Node> {
        let k = n_all as f64 - idx;
        if k >= 0.0 && js::is_integer(k) { nodes.get(k as usize).ok_or_else(bad_text) } else { Err(bad_text()) }
    };
    // world box -> parameter ranges of straight directions
    let dg = len(sub(bbox.max, bbox.min));
    let diag = if nonzero(dg) { dg } else { 1.0 };
    let mid = mul(add(bbox.min, bbox.max), 0.5);

    let mut st = State {
        curves,
        surfs,
        new_curves: Vec::new(),
        new_surfs: Vec::new(),
        curve_memo: HashMap::new(),
        surf_memo: HashMap::new(),
        plane_surf: Vec::new(),
        max_err: 0.0,
        approximated: 0.0,
    };
    let loc_of = |i: f64| -> R<M12> {
        if i >= 0.0 && js::is_integer(i) { locs.get(i as usize).copied().ok_or_else(bad_text) } else { Err(bad_text()) }
    };

    let mut out: Vec<OutNode> = Vec::new();
    let mut memo: HashMap<String, usize> = HashMap::new();
    fn visit<'a>(
        idx: f64,
        m: &M12,
        st: &mut State,
        nodes_at: &dyn Fn(f64) -> R<&'a Node>,
        loc_of: &dyn Fn(f64) -> R<M12>,
        g: &M12,
        mid: V3,
        diag: f64,
        out: &mut Vec<OutNode>,
        memo: &mut HashMap<String, usize>,
    ) -> R<usize> {
        let k = format!("{}|{}", js::num_str(idx), key(m));
        if let Some(p) = memo.get(&k) {
            return Ok(*p);
        }
        let nd = nodes_at(idx)?;
        let mut kids: Vec<(char, usize)> = Vec::new();
        for c in &nd.children {
            let lm = loc_of(c.2)?;
            let n = visit(c.1, &mul_m(m, &lm), st, nodes_at, loc_of, g, mid, diag, out, memo)?;
            kids.push((c.0, n));
        }
        let mut geo: Vec<String> = Vec::new();
        let ll = |l: f64| -> R<M12> { Ok(mul_m(m, &loc_of(l)?)) };
        let range_for = |mm: &M12| Range { centre: ap(&inv_m(mm), mid), diag };
        if nd.ty == "Ve" {
            let tol = js::str_num(nd.geo.first().map(String::as_str).unwrap_or("undefined"));
            let p: Vec<f64> = words(nd.geo.get(1).map(String::as_str).unwrap_or("")).iter().map(|s| js::str_num(s)).collect();
            let pv = [p.first().copied().unwrap_or(f64::NAN), p.get(1).copied().unwrap_or(f64::NAN), p.get(2).copied().unwrap_or(f64::NAN)];
            geo.push(fmt(tol));
            geo.push(pt_text(ap(g, ap(m, pv))));
            for ln in nd.geo.iter().skip(2) {
                let t = words(ln);
                match t.first().copied() {
                    Some("0") => continue,
                    Some("1") => {
                        let ci = st.curve_idx(num_of(&t, 2), &ll(num_of(&t, 3))?, g, &range_for)?;
                        geo.push(format!("1 {} {} 0", tk(&t, 1), ci));
                    }
                    Some("2") | Some("3") => {
                        let s = st.surf_idx(num_of(&t, 3), &ll(num_of(&t, 4))?, g, &range_for)?;
                        if !st.plane_surf.contains(&s) {
                            geo.push(format!("{} {} {} {} 0", tk(&t, 0), tk(&t, 1), tk(&t, 2), s));
                        }
                    }
                    _ => {}
                }
            }
            geo.push("0 0".to_string());
        } else if nd.ty == "Ed" {
            let h = words(nd.geo.first().map(String::as_str).unwrap_or(""));
            let mut reps: Vec<String> = Vec::new();
            for ln in nd.geo.iter().skip(1) {
                let t = words(ln);
                match t.first().copied() {
                    Some("0") if t.len() == 1 => continue,
                    Some("1") => {
                        let ci = st.curve_idx(num_of(&t, 1), &ll(num_of(&t, 2))?, g, &range_for)?;
                        reps.push(format!("1  {} 0 {} {}", ci, tk(&t, 3), tk(&t, 4)));
                    }
                    Some("2") => {
                        let s = st.surf_idx(num_of(&t, 2), &ll(num_of(&t, 3))?, g, &range_for)?;
                        if !st.plane_surf.contains(&s) {
                            reps.push(format!("2  {} {} 0 {} {}", tk(&t, 1), s, tk(&t, 4), tk(&t, 5)));
                        }
                    }
                    Some("3") => {
                        let t2 = tk(&t, 2);
                        let digits = t2.bytes().take_while(u8::is_ascii_digit).count();
                        let (c2b, cont) = if digits > 0 && digits < t2.len() {
                            (t2[..digits].to_string(), t2[digits..].to_string())
                        } else {
                            (t2.clone(), String::new())
                        };
                        let s = st.surf_idx(num_of(&t, 3), &ll(num_of(&t, 4))?, g, &range_for)?;
                        if !st.plane_surf.contains(&s) {
                            reps.push(format!("3  {} {}{} {} 0 {} {}", tk(&t, 1), c2b, cont, s, tk(&t, 5), tk(&t, 6)));
                        }
                    }
                    _ => {}
                }
            }
            geo.push(format!(" {} {} {} {}", tk(&h, 0), tk(&h, 1), tk(&h, 2), tk(&h, 3)));
            geo.extend(reps);
            geo.push("0".to_string());
        } else if nd.ty == "Fa" {
            let t = words(nd.geo.first().map(String::as_str).unwrap_or(""));
            let s = st.surf_idx(num_of(&t, 2), &ll(num_of(&t, 3))?, g, &range_for)?;
            geo.push(format!("{}  {} {} 0", tk(&t, 0), tk(&t, 1), s));
        }
        out.push(OutNode { ty: nd.ty.clone(), geo, flags: nd.flags.clone(), kids });
        memo.insert(k, out.len());
        Ok(out.len())
    }
    let root_m = loc_of(root_loc)?;
    let root_pos = visit(root_idx, &root_m, &mut st, &node_at, &loc_of, &g, mid, diag, &mut out, &mut memo)?;
    // tolerances: raised to cover the interpolation (vertices, edges, faces)
    let tl = js::max(1e-7, 3.0 * st.max_err + 1e-9);
    let tl = js::str_num(&fmt(tl));
    for o in out.iter_mut() {
        if o.ty == "Ve"
            && let Some(g0) = o.geo.first_mut()
        {
            *g0 = fmt(js::max(js::str_num(g0), tl));
        }
        if o.ty == "Ed"
            && let Some(g0) = o.geo.first().cloned()
        {
            let mut h: Vec<String> = words(&g0).iter().map(|s| s.to_string()).collect();
            if let Some(h0) = h.first_mut() {
                *h0 = fmt(js::max(js::str_num(h0), tl));
            }
            o.geo[0] = format!(" {}", h.join(" "));
        }
        if o.ty == "Fa"
            && let Some(g0) = o.geo.first().cloned()
        {
            let t: Vec<String> = g0.split(js_ws).filter(|x| !x.is_empty()).map(str::to_string).collect();
            let t1 = fmt(js::max(js::str_num(t.get(1).map(String::as_str).unwrap_or("undefined")), tl));
            o.geo[0] = format!(
                "{}  {} {} {}",
                t.first().cloned().unwrap_or_else(|| "undefined".into()),
                t1,
                t.get(2).cloned().unwrap_or_else(|| "undefined".into()),
                t.get(3).cloned().unwrap_or_else(|| "undefined".into())
            );
        }
    }
    let m2 = out.len();
    let idx_of = |pos: usize| m2 - pos + 1;
    let mut sh: Vec<String> = Vec::new();
    for o in &out {
        sh.push(o.ty.clone());
        sh.extend(o.geo.iter().cloned());
        sh.push(String::new());
        sh.push(o.flags.clone());
        let mut s = if o.kids.is_empty() {
            String::new()
        } else {
            format!("{} ", o.kids.iter().map(|(c, n)| format!("{}{} 0", c, idx_of(*n))).collect::<Vec<_>>().join(" "))
        };
        s.push('*');
        sh.push(s);
    }
    let text2 = [
        header,
        "Locations 0".to_string(),
        c2_text,
        format!("Curves {}", st.new_curves.len()),
        st.new_curves.join(""),
        "Polygon3D 0".to_string(),
        "PolygonOnTriangulations 0".to_string(),
        format!("Surfaces {}", st.new_surfs.len()),
        st.new_surfs.join(""),
        "Triangulations 0".to_string(),
        String::new(),
        format!("TShapes {m2}"),
        sh.join("\n"),
        String::new(),
        format!("{}{} 0", root_o, idx_of(root_pos)),
        String::new(),
    ]
    .join("\n");
    Ok(Mapped3 { text: text2, deviation: st.max_err, approximated: st.approximated })
}

struct State {
    curves: Vec<Option<Curve>>,
    surfs: Vec<Option<Surface>>,
    new_curves: Vec<String>,
    new_surfs: Vec<String>,
    curve_memo: HashMap<String, usize>,
    surf_memo: HashMap<String, usize>,
    plane_surf: Vec<usize>,
    max_err: f64,
    approximated: f64,
}

impl State {
    fn curve_idx(&mut self, ci: f64, m: &M12, g: &M12, range_for: &dyn Fn(&M12) -> Range) -> R<usize> {
        let k = format!("{}|{}", js::num_str(ci), key(m));
        if let Some(i) = self.curve_memo.get(&k) {
            return Ok(*i);
        }
        let tm = mul_m(g, m);
        let c = if ci >= 0.0 && js::is_integer(ci) { self.curves.get(ci as usize).and_then(Option::as_ref) } else { None };
        let mapped = match c {
            Some(c) => map_curve(c, &tm, &range_for(m)),
            None => err("a curve".into()),
        };
        let (rec, e) = match mapped {
            Ok(r) => r,
            Err(GtrsfError(msg)) => {
                // /^a (\S+) curve$/
                let ty = msg.strip_prefix("a ").and_then(|s| s.strip_suffix(" curve")).filter(|s| !s.is_empty() && !s.contains(js_ws));
                return err(match ty {
                    Some(ty) if msg != "a curve" => t("model.brep_gtrsf.curve_type", &[("type", F::S(ty.to_string()))]),
                    _ => t("model.brep_gtrsf.curve", &[]),
                });
            }
        };
        self.new_curves.push(curve_record(&rec));
        if nonzero(e) {
            self.max_err = js::max(self.max_err, e);
            self.approximated += 1.0;
        }
        self.curve_memo.insert(k, self.new_curves.len());
        Ok(self.new_curves.len())
    }

    fn surf_idx(&mut self, si: f64, m: &M12, g: &M12, range_for: &dyn Fn(&M12) -> Range) -> R<usize> {
        let k = format!("{}|{}", js::num_str(si), key(m));
        if let Some(i) = self.surf_memo.get(&k) {
            return Ok(*i);
        }
        let tm = mul_m(g, m);
        let s = if si >= 0.0 && js::is_integer(si) { self.surfs.get(si as usize).and_then(Option::as_ref) } else { None };
        let mapped = match s {
            Some(s) => map_surface(s, &tm, &range_for(m)),
            None => err("a surface".into()),
        };
        let (rec, e) = match mapped {
            Ok(r) => r,
            Err(GtrsfError(msg)) => {
                let ty = msg.strip_prefix("a ").and_then(|s| s.strip_suffix(" surface")).filter(|s| !s.is_empty() && !s.contains(js_ws));
                return err(match ty {
                    Some(ty) if msg != "a surface" => t("model.brep_gtrsf.surface_type", &[("type", F::S(ty.to_string()))]),
                    _ => t("model.brep_gtrsf.surface", &[]),
                });
            }
        };
        match rec {
            Mapped::Plane { p, n, x, y } => {
                self.new_surfs.push(format!("1 {} {} {} {}\n", pt_text(p), pt_text(n), pt_text(x), pt_text(y)));
                self.plane_surf.push(self.new_surfs.len());
            }
            Mapped::Rec(r) => self.new_surfs.push(surf_record(&r)),
        }
        if nonzero(e) {
            self.max_err = js::max(self.max_err, e);
            self.approximated += 1.0;
        }
        self.surf_memo.insert(k, self.new_surfs.len());
        Ok(self.new_surfs.len())
    }
}

/// The result as the JSON the oracle compares.
pub fn mapped_json(r: &R<Mapped3>) -> Value {
    match r {
        Ok(m) => json!({ "ok": { "text": m.text, "deviation": m.deviation, "approximated": m.approximated } }),
        Err(GtrsfError(e)) => json!({ "error": e }),
    }
}
