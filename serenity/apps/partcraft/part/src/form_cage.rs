//! form.js (0.17.0), the cage model: the typed form (`Form`, `Sym`), the subdivision mesh (`meshOf`, `topo`,
//! `subdivide`), the exact limit masks, the Bezier patches and the primitives. Every edit is a pure function
//! form -> new form, as in the JS; a refusal is `Err(message)` (the JS throws `Error(message)`).
//!
//! Spec gap (only reachable with data `readForm` refuses): an axis name that is an `Object.prototype` key (which `readForm` accepts) is read as the x axis.

use crate::i18n::{self, F};
use crate::js;
use crate::jv;
use crate::vec as V;
use crate::vec::{M4, V3};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub type R<T> = Result<T, String>;
pub type EKey = (usize, usize);

pub const FORMAT: &str = "partcraft-form";
pub const VERSION: f64 = 4.0;
pub const MIN_WEIGHT: f64 = 0.1;
pub const MAX_WEIGHT: f64 = 10.0;
pub const MAX_SECTORS: usize = 64;
pub const SHARP: f64 = 10.0;
pub const MAX_VERTS: usize = 20000;
pub const MAX_FACES: usize = 20000;
pub const OUTLINE_MAX: usize = 128;
pub const TAU: f64 = 2.0 * core::f64::consts::PI;

/// `WEIGHT_WORDS` of form-weight-words.js: the English the 0.17 point-weight messages stand on until the catalog has them.
pub const WEIGHT_WORDS: [(&str, &str); 7] = [
    ("form.point_weight", "Point weight"),
    ("form.act.set_weight", "Set"),
    ("form.act.point_weight", "Point weight"),
    (
        "form.weight_title",
        "Give the picked points this weight, {min} to {max}. Above 1 pulls the smooth sheet toward the point harder than its neighbours do, below 1 softer. 1 is normal.",
    ),
    ("form.err.point_weight", "A point weight runs from {min} to {max}."),
    ("form.err.pick_weight", "Pick at least one cage point first."),
    ("form.file.weights", "The file\u{2019}s point weights are damaged."),
];

/// `fw(key, vars)`: the catalog's string when it has one, else the English above.
pub fn fw(key: &str, fills: &[(&str, F)]) -> String {
    if i18n::has(key) {
        return i18n::t(key, fills);
    }
    match WEIGHT_WORDS.iter().find(|(k, _)| *k == key) {
        Some((_, text)) => i18n::fill(text, fills),
        None => i18n::t(key, fills),
    }
}
/// `fail(key, fills)`: the JS throws; here the message comes back as the error.
pub fn fail<T>(key: &str, fills: &[(&str, F)]) -> R<T> {
    Err(fw(key, fills))
}
/// The message of a key (what `t(key)` gives, for comparing a caught error).
pub fn msg(key: &str) -> String {
    fw(key, &[])
}

/// `ek(a, b)` as a pair (the JS joins it as `"a,b"`).
pub fn ek(a: usize, b: usize) -> EKey {
    if a < b { (a, b) } else { (b, a) }
}
/// The JS text of a key.
pub fn ek_text(k: EKey) -> String {
    format!("{},{}", k.0, k.1)
}
/// `keyPair(k)` of the text `"a,b"`.
pub fn key_pair_text(k: &str) -> Option<EKey> {
    let (a, b) = k.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}
/// `keyPair(k)`.
pub fn key_pair(k: EKey) -> [usize; 2] {
    [k.0, k.1]
}

/// The symmetry of a cage.
#[derive(Clone, Debug, PartialEq)]
pub enum Sym {
    /// `{ axis: 'x'|'y'|'z', at, side }`: the short way of an axis plane.
    Axis { name: String, at: f64, side: f64 },
    /// `{ origin, normal, side, ref? }`.
    Plane { origin: V3, normal: V3, side: f64, reff: Option<String> },
    /// `{ kind: 'circular', origin, axis, start, count, mirror?, ref? }`.
    Circular(Circ),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Circ {
    pub origin: V3,
    pub axis: V3,
    pub start: V3,
    pub count: usize,
    pub mirror: bool,
    pub reff: Option<String>,
}
impl Sym {
    pub fn is_circ(&self) -> bool {
        matches!(self, Sym::Circular(_))
    }
    pub fn side(&self) -> f64 {
        match self {
            Sym::Axis { side, .. } | Sym::Plane { side, .. } => *side,
            Sym::Circular(_) => 1.0,
        }
    }
    /// The JSON the cage stores.
    pub fn to_value(&self) -> Value {
        fn r(s: &Option<String>) -> Option<Value> {
            s.as_ref().map(|f| jv::obj(vec![("kind", "ref".into()), ("feature", f.as_str().into())]))
        }
        match self {
            Sym::Axis { name, at, side } => jv::obj(vec![("axis", name.as_str().into()), ("at", jv::num(*at)), ("side", jv::num(*side))]),
            Sym::Plane { origin, normal, side, reff } => {
                let mut v = vec![("origin", jv::pt3(*origin)), ("normal", jv::pt3(*normal)), ("side", jv::num(*side))];
                if let Some(x) = r(reff) {
                    v.push(("ref", x));
                }
                jv::obj(v)
            }
            Sym::Circular(c) => {
                let mut v = vec![
                    ("kind", "circular".into()),
                    ("origin", jv::pt3(c.origin)),
                    ("axis", jv::pt3(c.axis)),
                    ("start", jv::pt3(c.start)),
                    ("count", jv::unum(c.count)),
                ];
                if c.mirror {
                    v.push(("mirror", true.into()));
                }
                if let Some(x) = r(&c.reff) {
                    v.push(("ref", x));
                }
                jv::obj(v)
            }
        }
    }
    /// A sym of a stored cage (trusted: `readForm` has been over it).
    pub fn from_value(v: &Value) -> Option<Sym> {
        if v.is_null() {
            return None;
        }
        let p3 = |k: &str| -> V3 {
            let a = jv::arr(v.get(k));
            let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
            [g(0), g(1), g(2)]
        };
        let reff = v.get("ref").and_then(|r| r.get("feature")).and_then(Value::as_str).map(str::to_string);
        let side = jv::as_num(v.get("side")).unwrap_or(1.0);
        if v.get("kind").is_some() {
            let count = jv::as_num(v.get("count")).map(|c| c.max(0.0) as usize).unwrap_or(0);
            return Some(Sym::Circular(Circ {
                origin: p3("origin"),
                axis: p3("axis"),
                start: p3("start"),
                count,
                mirror: jv::is_true(v.get("mirror")),
                reff,
            }));
        }
        if v.get("origin").is_some() {
            return Some(Sym::Plane { origin: p3("origin"), normal: p3("normal"), side, reff });
        }
        Some(Sym::Axis { name: jv::as_str(v.get("axis")).unwrap_or("x").to_string(), at: jv::as_num(v.get("at")).unwrap_or(0.0), side })
    }
}

/// A cage: `{ format, version, verts, faces, creases:[[a,b,w]], corners:[v], sym, weights?:[[v,w]] }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub version: u32,
    pub verts: Vec<V3>,
    pub faces: Vec<Vec<usize>>,
    pub creases: Vec<(usize, usize, f64)>,
    pub corners: Vec<usize>,
    pub sym: Option<Sym>,
    pub weights: Vec<(usize, f64)>,
}

/// `emptyForm()`.
pub fn empty_form() -> Form {
    Form { version: 1, verts: Vec::new(), faces: Vec::new(), creases: Vec::new(), corners: Vec::new(), sym: None, weights: Vec::new() }
}
/// `isCirc(sym)`.
pub fn is_circ(sym: &Option<Sym>) -> bool {
    matches!(sym, Some(Sym::Circular(_)))
}
/// `versionOf(form)`.
pub fn version_of(f: &Form) -> u32 {
    if !f.weights.is_empty() {
        4
    } else if is_circ(&f.sym) {
        3
    } else if matches!(f.sym, Some(Sym::Plane { .. })) {
        2
    } else {
        1
    }
}
/// `okWeight(w)`.
pub fn ok_weight(w: f64) -> bool {
    (MIN_WEIGHT..=MAX_WEIGHT).contains(&w)
}
/// `weightMap(f)`: the later of two entries for a point wins.
pub fn weight_map(f: &Form) -> HashMap<usize, f64> {
    f.weights.iter().copied().collect()
}
/// `weightOf(form, v)`: the weight of cage point v (1 when it has none; the first entry counts, as `find` does).
pub fn weight_of(form: &Form, v: usize) -> f64 {
    form.weights.iter().find(|x| x.0 == v).map(|x| x.1).unwrap_or(1.0)
}
/// `giveWeight(f, v, w)`: a new point v of f gets weight w (1 is not listed).
pub fn give_weight(f: &mut Form, v: usize, w: f64) {
    if w != 1.0 {
        f.weights.push((v, w));
    }
}
/// `meanWeight(map, ids)`.
pub fn mean_weight(map: &HashMap<usize, f64>, ids: &[usize]) -> f64 {
    ids.iter().fold(0.0, |s, v| s + map.get(v).copied().unwrap_or(1.0)) / ids.len() as f64
}
/// `stamp(f)`: the weights in order with no 1s, and the version the cage now needs.
pub fn stamp(mut f: Form) -> Form {
    if !f.weights.is_empty() {
        let mut order: Vec<usize> = Vec::new();
        let mut m: HashMap<usize, f64> = HashMap::new();
        for (v, w) in &f.weights {
            if !m.contains_key(v) {
                order.push(*v);
            }
            m.insert(*v, *w);
        }
        let mut list: Vec<(usize, f64)> = order.iter().map(|v| (*v, m[v])).filter(|(_, w)| *w != 1.0).collect();
        list.sort_by_key(|x| x.0);
        f.weights = list;
    }
    f.version = version_of(&f);
    f
}
impl Form {
    /// `clone(form)`: a copy at the version the cage needs.
    pub fn cloned(&self) -> Form {
        let mut f = self.clone();
        f.version = version_of(&f);
        f
    }
    pub fn to_value(&self) -> Value {
        let mut v = vec![
            ("format", Value::from(FORMAT)),
            ("version", Value::from(self.version)),
            ("verts", Value::Array(self.verts.iter().map(|p| jv::pt3(*p)).collect())),
            ("faces", Value::Array(self.faces.iter().map(|f| Value::Array(f.iter().map(|&i| jv::unum(i)).collect())).collect())),
            (
                "creases",
                Value::Array(self.creases.iter().map(|c| Value::Array(vec![jv::unum(c.0), jv::unum(c.1), jv::num(c.2)])).collect()),
            ),
            ("corners", Value::Array(self.corners.iter().map(|&c| jv::unum(c)).collect())),
            ("sym", self.sym.as_ref().map(Sym::to_value).unwrap_or(Value::Null)),
        ];
        if !self.weights.is_empty() {
            v.push(("weights", Value::Array(self.weights.iter().map(|c| Value::Array(vec![jv::unum(c.0), jv::num(c.1)])).collect())));
        }
        jv::obj(v)
    }
    /// A cage from its JSON as stored (trusted shape; use `read_form` for a file).
    pub fn from_value(v: &Value) -> Option<Form> {
        // a JSON null is a NaN the JS had (`box(NaN)`)
        let nums = |a: &Value| -> Option<Vec<f64>> {
            a.as_array()?.iter().map(|x| if x.is_null() { Some(f64::NAN) } else { jv::as_num(Some(x)) }).collect()
        };
        let verts = v
            .get("verts")?
            .as_array()?
            .iter()
            .map(|p| nums(p).filter(|x| x.len() == 3).map(|x| [x[0], x[1], x[2]]))
            .collect::<Option<Vec<_>>>()?;
        let faces = v
            .get("faces")?
            .as_array()?
            .iter()
            .map(|f| nums(f).map(|x| x.iter().map(|&i| i as usize).collect::<Vec<_>>()))
            .collect::<Option<Vec<_>>>()?;
        let creases = match v.get("creases").and_then(Value::as_array) {
            Some(cs) => cs
                .iter()
                .map(|c| nums(c).filter(|x| x.len() == 3).map(|x| (x[0] as usize, x[1] as usize, x[2])))
                .collect::<Option<Vec<_>>>()?,
            None => Vec::new(),
        };
        let corners = match v.get("corners").and_then(Value::as_array) {
            Some(cs) => cs.iter().map(|c| c.as_f64().map(|x| x as usize)).collect::<Option<Vec<_>>>()?,
            None => Vec::new(),
        };
        let weights = match v.get("weights").and_then(Value::as_array) {
            Some(cs) => cs.iter().map(|c| nums(c).filter(|x| x.len() == 2).map(|x| (x[0] as usize, x[1]))).collect::<Option<Vec<_>>>()?,
            None => Vec::new(),
        };
        let sym = v.get("sym").and_then(Sym::from_value);
        let version = jv::as_num(v.get("version")).map(|x| x as u32).unwrap_or(1);
        Some(Form { version, verts, faces, creases, corners, sym, weights })
    }
    /// Every vertex number the faces, creases, corners and weights use is a vertex of the cage.
    pub fn indices_ok(&self) -> bool {
        let n = self.verts.len();
        self.faces.iter().all(|f| f.iter().all(|&v| v < n))
            && self.creases.iter().all(|c| c.0 < n && c.1 < n)
            && self.corners.iter().all(|&v| v < n)
            && self.weights.iter().all(|c| c.0 < n)
    }
}

pub fn avg(pts: &[V3]) -> V3 {
    let mut s = [0.0; 3];
    for p in pts {
        s[0] += p[0];
        s[1] += p[1];
        s[2] += p[2];
    }
    let n = if pts.is_empty() { 1.0 } else { pts.len() as f64 };
    [s[0] / n, s[1] / n, s[2] / n]
}
/// `lerp3(a, b, t)`.
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
/// `mid2(a, b)`.
pub fn mid2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}
type P4 = [f64; 4];
/// `avg` / `avg4` (a mesh without weights keeps its fourth component 0).
fn avg4(pts: &[P4]) -> P4 {
    let mut s = [0.0; 4];
    for p in pts {
        for k in 0..4 {
            s[k] += p[k];
        }
    }
    let n = if pts.is_empty() { 1.0 } else { pts.len() as f64 };
    [s[0] / n, s[1] / n, s[2] / n, s[3] / n]
}
fn comb4(terms: &[(f64, P4)]) -> P4 {
    let mut s = [0.0; 4];
    for (w, p) in terms {
        for k in 0..4 {
            s[k] += w * p[k];
        }
    }
    s
}
fn lerp4(a: P4, b: P4, u: f64) -> P4 {
    [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * u)
}
/// `deh(h)`.
pub fn deh(h: P4) -> V3 {
    [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
}
/// `sizeOf(form)`.
pub fn size_of(form: &Form) -> f64 {
    let mut s: f64 = 0.0;
    for p in &form.verts {
        s = s.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
    }
    s.max(1.0)
}
/// `inRange(p)`.
pub fn in_range(p: &V3) -> bool {
    p.iter().all(|x| x.is_finite() && x.abs() <= 1e6)
}

// ---------------------------------------------------------------- internal mesh + topology

#[derive(Clone, Debug)]
pub struct Track {
    pub root: usize,
    pub uv: Vec<[f64; 2]>,
}
/// The subdivision mesh of a form: points (with weights `(w x, w y, w z, w)` when `h`), faces, crease weights
/// (`INFINITY` = sharp) and corners.
#[derive(Clone, Debug)]
pub struct Mesh {
    pub p: Vec<P4>,
    pub f: Vec<Vec<usize>>,
    pub w: HashMap<EKey, f64>,
    pub c: HashSet<usize>,
    pub h: bool,
    pub track: Option<Vec<Track>>,
}

/// `meshOf(form)`.
pub fn mesh_of(form: &Form) -> Mesh {
    let mut w = HashMap::new();
    for &(a, b, x) in &form.creases {
        w.insert(ek(a, b), if x >= SHARP { f64::INFINITY } else { x });
    }
    let wm = if form.weights.is_empty() { None } else { Some(weight_map(form)) };
    let p = match &wm {
        Some(wm) => form
            .verts
            .iter()
            .enumerate()
            .map(|(v, p)| {
                let k = wm.get(&v).copied().unwrap_or(1.0);
                [k * p[0], k * p[1], k * p[2], k]
            })
            .collect(),
        None => form.verts.iter().map(|p| [p[0], p[1], p[2], 0.0]).collect(),
    };
    Mesh { p, f: form.faces.clone(), w, c: form.corners.iter().copied().collect(), h: wm.is_some(), track: None }
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub key: EKey,
    pub f: Vec<usize>,
    pub w: f64,
}
/// Edges in the order met, faces per vertex, edge keys per vertex.
#[derive(Clone, Debug)]
pub struct Topo {
    pub edges: Vec<Edge>,
    pub idx: HashMap<EKey, usize>,
    pub vf: Vec<Vec<usize>>,
    pub ve: Vec<Vec<EKey>>,
}
impl Topo {
    pub fn e(&self, k: EKey) -> Option<&Edge> {
        self.idx.get(&k).and_then(|&i| self.edges.get(i))
    }
}
/// `topo(m)`.
pub fn topo(m: &Mesh) -> Topo {
    let mut edges: Vec<Edge> = Vec::new();
    let mut idx: HashMap<EKey, usize> = HashMap::new();
    let mut vf: Vec<Vec<usize>> = vec![Vec::new(); m.p.len()];
    let mut ve: Vec<Vec<EKey>> = vec![Vec::new(); m.p.len()];
    for (fi, f) in m.f.iter().enumerate() {
        for k in 0..f.len() {
            let v = f[k];
            let w = f[(k + 1) % f.len()];
            if let Some(x) = vf.get_mut(v) {
                x.push(fi);
            }
            let key = ek(v, w);
            let i = match idx.get(&key) {
                Some(&i) => i,
                None => {
                    edges.push(Edge { a: v.min(w), b: v.max(w), key, f: Vec::new(), w: 0.0 });
                    idx.insert(key, edges.len() - 1);
                    if let Some(x) = ve.get_mut(v) {
                        x.push(key);
                    }
                    if let Some(x) = ve.get_mut(w) {
                        x.push(key);
                    }
                    edges.len() - 1
                }
            };
            edges[i].f.push(fi);
        }
    }
    for e in &mut edges {
        e.w = if e.f.len() < 2 { f64::INFINITY } else { m.w.get(&e.key).copied().filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0) };
    }
    Topo { edges, idx, vf, ve }
}

fn other(e: &Edge, v: usize) -> usize {
    if e.a == v { e.b } else { e.a }
}
/// `sharpAt(t, v, finite)`.
pub fn sharp_at<'a>(t: &'a Topo, v: usize, finite: bool) -> Vec<&'a Edge> {
    t.ve[v].iter().filter_map(|k| t.e(*k)).filter(|e| if finite { e.w > 0.0 } else { e.w == f64::INFINITY }).collect()
}
/// `isCorner(m, t, v, s)`.
pub fn is_corner(m: &Mesh, t: &Topo, v: usize, s: &[&Edge]) -> bool {
    m.c.contains(&v) || s.len() > 2 || (s.len() == 2 && t.vf[v].len() == 1)
}

/// `subdivide(m, track)`: one Catmull-Clark step.
pub fn subdivide(m: &Mesh, track: Option<&Vec<Track>>) -> Mesh {
    let t = topo(m);
    let n_v = m.p.len();
    let fp: Vec<P4> = m.f.iter().map(|f| avg4(&f.iter().map(|&v| m.p[v]).collect::<Vec<_>>())).collect();
    let mut e_idx: HashMap<EKey, usize> = HashMap::new();
    let mut p: Vec<P4> = vec![[0.0; 4]; n_v];
    for (i, e) in t.edges.iter().enumerate() {
        e_idx.insert(e.key, n_v + i);
        let mid = lerp4(m.p[e.a], m.p[e.b], 0.5);
        let q = if e.w >= 1.0 {
            mid
        } else {
            let sm = avg4(&[m.p[e.a], m.p[e.b], fp[e.f[0]], fp[e.f[1]]]);
            if e.w > 0.0 { lerp4(sm, mid, e.w) } else { sm }
        };
        p.push(q);
    }
    for q in &fp {
        p.push(*q);
    }
    for v in 0..n_v {
        let pv = m.p[v];
        let n = t.ve[v].len();
        if n == 0 {
            p[v] = pv;
            continue;
        }
        let nf = n as f64;
        let q = avg4(&t.vf[v].iter().map(|&fi| fp[fi]).collect::<Vec<_>>());
        let r = avg4(
            &t.ve[v]
                .iter()
                .map(|k| {
                    let e = &t.edges[t.idx[k]];
                    lerp4(m.p[e.a], m.p[e.b], 0.5)
                })
                .collect::<Vec<_>>(),
        );
        let smooth = comb4(&[(1.0 / nf, q), (2.0 / nf, r), ((nf - 3.0) / nf, pv)]);
        let s = sharp_at(&t, v, true);
        let corner = is_corner(m, &t, v, &s);
        if s.len() < 2 && !corner {
            p[v] = smooth;
            continue;
        }
        let sharp_p =
            if corner { pv } else { comb4(&[(1.0 / 8.0, m.p[other(s[0], v)]), (6.0 / 8.0, pv), (1.0 / 8.0, m.p[other(s[1], v)])]) };
        let sh = if m.c.contains(&v) { f64::INFINITY } else { s.iter().fold(0.0, |a, e| a + e.w) / s.len() as f64 };
        p[v] = if sh >= 1.0 { sharp_p } else { lerp4(smooth, sharp_p, sh) };
    }
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut nt: Option<Vec<Track>> = track.map(|_| Vec::new());
    for (fi, f) in m.f.iter().enumerate() {
        let fv = n_v + t.edges.len() + fi;
        let l = f.len();
        for k in 0..l {
            let c = f[k];
            faces.push(vec![c, e_idx[&ek(c, f[(k + 1) % l])], fv, e_idx[&ek(f[(k + l - 1) % l], c)]]);
            if let (Some(tr), Some(out)) = (track, nt.as_mut()) {
                let u = &tr[fi].uv;
                let cx = u.iter().fold(0.0, |s, q| s + q[0]) / l as f64;
                let cy = u.iter().fold(0.0, |s, q| s + q[1]) / l as f64;
                out.push(Track { root: tr[fi].root, uv: vec![u[k], mid2(u[k], u[(k + 1) % l]), [cx, cy], mid2(u[(k + l - 1) % l], u[k])] });
            }
        }
    }
    let mut w: HashMap<EKey, f64> = HashMap::new();
    for e in &t.edges {
        if e.f.len() < 2 {
            continue;
        }
        let Some(&x) = m.w.get(&e.key) else { continue };
        if !(x > 0.0) {
            continue;
        }
        let w2 = if x == f64::INFINITY { f64::INFINITY } else { x - 1.0 };
        if w2 > 0.0 {
            let mi = e_idx[&e.key];
            w.insert(ek(e.a, mi), w2);
            w.insert(ek(mi, e.b), w2);
        }
    }
    Mesh { p, f: faces, w, c: m.c.clone(), h: m.h, track: nt }
}

/// `limitPoint(m, t, v)`: the exact limit position of vertex v of an all-quad mesh.
pub fn limit_point(m: &Mesh, t: &Topo, v: usize) -> V3 {
    let h = limit_mask(m, t, v);
    if m.h { deh(h) } else { [h[0], h[1], h[2]] }
}
/// `limitMask(m, t, v)`: the limit mask applied to the mesh's own points.
pub fn limit_mask(m: &Mesh, t: &Topo, v: usize) -> P4 {
    let s = sharp_at(t, v, true);
    let pv = m.p[v];
    if is_corner(m, t, v, &s) {
        return pv;
    }
    if s.len() == 2 {
        return comb4(&[(1.0 / 6.0, m.p[other(s[0], v)]), (4.0 / 6.0, pv), (1.0 / 6.0, m.p[other(s[1], v)])]);
    }
    let n = t.ve[v].len();
    let nf = n as f64;
    let mut terms: Vec<(f64, P4)> = vec![(nf * nf, pv)];
    for k in &t.ve[v] {
        terms.push((4.0, m.p[other(&t.edges[t.idx[k]], v)]));
    }
    for &fi in &t.vf[v] {
        let f = &m.f[fi];
        let p = f.iter().position(|&x| x == v).unwrap_or(0);
        terms.push((1.0, f.get((p + 2) % 4).map(|&x| m.p[x]).unwrap_or([f64::NAN; 4])));
    }
    comb4(&terms.iter().map(|(w, p)| (w / (nf * (nf + 5.0)), *p)).collect::<Vec<_>>())
}

/// `ring(m, t, v)`: the ordered one-ring of an interior vertex of a quad mesh, `(edge neighbour, face diagonal)`.
fn ring(m: &Mesh, t: &Topo, v: usize) -> Option<Vec<(usize, usize)>> {
    let mut out = Vec::new();
    let first = *t.vf[v].first()?;
    let mut fi = first;
    for _ in 0..64 {
        let f = &m.f[fi];
        let p = f.iter().position(|&x| x == v)?;
        out.push((*f.get((p + 1) % 4)?, *f.get((p + 2) % 4)?));
        let prev = *f.get((p + 3) % 4)?;
        let e = t.e(ek(v, prev))?;
        if e.f.len() < 2 {
            return None;
        }
        fi = if e.f[0] == fi { e.f[1] } else { e.f[0] };
        if fi == first {
            return if out.len() == t.ve[v].len() { Some(out) } else { None };
        }
    }
    None
}

/// `tangentNormal(m, t, v)`: the unit normal of the limit surface at an interior vertex (Halstead's tangent masks).
pub fn tangent_normal(m: &Mesh, t: &Topo, v: usize) -> Option<V3> {
    let r = ring(m, t, v)?;
    let n = r.len() as f64;
    let c = js::cos(2.0 * core::f64::consts::PI / n);
    let a_ = 1.0 + c + js::cos(core::f64::consts::PI / n) * js::sqrt(2.0 * (9.0 + c));
    let mut t1 = [0.0; 3];
    let mut t2 = [0.0; 3];
    let s = if m.h { Some(deh(limit_mask(m, t, v))) } else { None };
    let pt = |i: usize| -> V3 {
        match s {
            Some(s) => {
                let h = m.p[i];
                [h[0] - s[0] * h[3], h[1] - s[1] * h[3], h[2] - s[2] * h[3]]
            }
            None => [m.p[i][0], m.p[i][1], m.p[i][2]],
        }
    };
    for (j, &(e, f)) in r.iter().enumerate() {
        let a = 2.0 * core::f64::consts::PI * j as f64 / n;
        let b = 2.0 * core::f64::consts::PI * (j + 1) as f64 / n;
        t1 = V::add(t1, V::add(V::mul(pt(e), a_ * js::cos(a)), V::mul(pt(f), js::cos(a) + js::cos(b))));
        t2 = V::add(t2, V::add(V::mul(pt(e), a_ * js::sin(a)), V::mul(pt(f), js::sin(a) + js::sin(b))));
    }
    let nn = V::cross(t1, t2);
    let l = V::len(nn);
    if l > 1e-300 { Some(V::mul(nn, 1.0 / l)) } else { None }
}

/// `sectorSize(m, t, fi, v)`: the faces in the sector of face fi around v (bounded by sharp edges).
pub fn sector_size(m: &Mesh, t: &Topo, fi: usize, v: usize) -> usize {
    let mut seen: HashSet<usize> = HashSet::from([fi]);
    for dir in [1i32, -1] {
        let mut cur = fi;
        for _ in 0..64 {
            let f = &m.f[cur];
            let p = f.iter().position(|&x| x == v).unwrap_or(0);
            let nb = if dir > 0 { f[(p + 1) % f.len()] } else { f[(p + f.len() - 1) % f.len()] };
            let Some(e) = t.e(ek(v, nb)) else { break };
            if e.w > 0.0 || e.f.len() < 2 {
                break;
            }
            let nx = if e.f[0] == cur { e.f[1] } else { e.f[0] };
            if seen.contains(&nx) {
                return seen.len();
            }
            seen.insert(nx);
            cur = nx;
        }
    }
    seen.len()
}

/// `regularCorner(m, t, fi, v)`: is v a regular corner of face fi (the patch there is exactly the limit surface)?
pub fn regular_corner(m: &Mesh, t: &Topo, fi: usize, v: usize) -> bool {
    let s = sharp_at(t, v, true);
    if is_corner(m, t, v, &s) {
        return sector_size(m, t, fi, v) == 1;
    }
    if s.len() == 2 {
        return sector_size(m, t, fi, v) == 2;
    }
    if s.len() == 1 {
        return false;
    }
    t.ve[v].len() == 4 && t.vf[v].len() == 4
}

// ---------------------------------------------------------------- Bezier patches

const MB: [[f64; 4]; 4] = [
    [1.0 / 6.0, 4.0 / 6.0, 1.0 / 6.0, 0.0],
    [0.0, 4.0 / 6.0, 2.0 / 6.0, 0.0],
    [0.0, 2.0 / 6.0, 4.0 / 6.0, 0.0],
    [0.0, 1.0 / 6.0, 4.0 / 6.0, 1.0 / 6.0],
];
/// A 4 x 4 Bezier net `b[i][j]` (points (w x, w y, w z, w) when the mesh is weighted, else the fourth is 0).
pub type Net = [[P4; 4]; 4];

/// `bern(u)`.
pub fn bern(u: f64) -> [f64; 4] {
    let o = 1.0 - u;
    [o.powi(3), 3.0 * u * o.powi(2), 3.0 * u * u * o, u.powi(3)]
}
/// `bernD(u)`.
pub fn bern_d(u: f64) -> [f64; 4] {
    let o = 1.0 - u;
    [-3.0 * o.powi(2), 3.0 * o.powi(2) - 6.0 * u * o, 6.0 * u * o - 3.0 * u * u, 3.0 * u * u]
}
/// `evalPatch(b, u, v)`; `h` = the net is rational.
pub fn eval_patch(b: &Net, h: bool, u: f64, v: f64) -> V3 {
    let bu = bern(u);
    let bv = bern(v);
    if h {
        let mut s = [0.0; 4];
        for i in 0..4 {
            for j in 0..4 {
                for k in 0..4 {
                    s[k] += bu[i] * bv[j] * b[i][j][k];
                }
            }
        }
        return deh(s);
    }
    let mut s = [0.0; 3];
    for i in 0..4 {
        for j in 0..4 {
            let w = bu[i] * bv[j];
            let p = b[i][j];
            s[0] += w * p[0];
            s[1] += w * p[1];
            s[2] += w * p[2];
        }
    }
    s
}
/// `patchNormal(b, u, v)`: the unit normal (du x dv) of a patch.
pub fn patch_normal(b: &Net, h: bool, u: f64, v: f64) -> V3 {
    let bu = bern(u);
    let bv = bern(v);
    let du = bern_d(u);
    let dv = bern_d(v);
    let mut su = [0.0; 3];
    let mut sv = [0.0; 3];
    let s = if h { Some(eval_patch(b, true, u, v)) } else { None };
    for i in 0..4 {
        for j in 0..4 {
            let p = b[i][j];
            for k in 0..3 {
                let q = match s {
                    Some(s) => p[k] - s[k] * p[3],
                    None => p[k],
                };
                su[k] += du[i] * bv[j] * q;
                sv[k] += bu[i] * dv[j] * q;
            }
        }
    }
    V::norm(V::cross(su, sv))
}

/// `across(m, t, fi, k)`: the grid points across the edge (c_k, c_k+1) of quad fi.
fn across(m: &Mesh, t: &Topo, fi: usize, k: usize) -> R<[P4; 2]> {
    let f = &m.f[fi];
    let (a, b) = (f[k], f[(k + 1) % 4]);
    let e = t.e(ek(a, b));
    let sharp = match e {
        Some(e) => e.w > 0.0 || e.f.len() < 2,
        None => true,
    };
    if sharp {
        let (ia, ib) = (f[(k + 3) % 4], f[(k + 2) % 4]);
        let out = |p: P4, q: P4| -> P4 { [0, 1, 2, 3].map(|i| 2.0 * p[i] - q[i]) };
        return Ok([out(m.p[a], m.p[ia]), out(m.p[b], m.p[ib])]);
    }
    let Some(e) = e else { return fail("form.err.quads", &[]) };
    let g = &m.f[if e.f[0] == fi { e.f[1] } else { e.f[0] }];
    if g.len() != 4 {
        return fail("form.err.quads", &[]);
    }
    let pa = g.iter().position(|&x| x == a).unwrap_or(0);
    let pb = g.iter().position(|&x| x == b).unwrap_or(0);
    let na = if g[(pa + 1) % 4] == b { g[(pa + 3) % 4] } else { g[(pa + 1) % 4] };
    let nb = if g[(pb + 1) % 4] == a { g[(pb + 3) % 4] } else { g[(pb + 1) % 4] };
    Ok([m.p[na], m.p[nb]])
}

/// `quadPatch(m, t, fi, limits)`: the Bezier net of quad fi and whether it is exact (all corners regular).
pub fn quad_patch(m: &Mesh, t: &Topo, fi: usize, limits: Option<&Vec<Option<P4>>>) -> R<(Net, bool)> {
    let f = &m.f[fi];
    if f.len() != 4 {
        return fail("form.err.quad_patch", &[]);
    }
    let mut g = [[[0.0f64; 4]; 4]; 4];
    g[1][1] = m.p[f[0]];
    g[2][1] = m.p[f[1]];
    g[2][2] = m.p[f[2]];
    g[1][2] = m.p[f[3]];
    let a0 = across(m, t, fi, 0)?;
    g[1][0] = a0[0];
    g[2][0] = a0[1];
    let a1 = across(m, t, fi, 1)?;
    g[3][1] = a1[0];
    g[3][2] = a1[1];
    let a2 = across(m, t, fi, 2)?;
    g[2][3] = a2[0];
    g[1][3] = a2[1];
    let a3 = across(m, t, fi, 3)?;
    g[0][2] = a3[0];
    g[0][1] = a3[1];
    let mut b: Net = [[[0.0; 4]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            if (i == 0 || i == 3) && (j == 0 || j == 3) {
                continue;
            }
            let mut s = [0.0; 4];
            for a in 0..4 {
                if MB[i][a] == 0.0 {
                    continue;
                }
                for c in 0..4 {
                    let w = MB[i][a] * MB[j][c];
                    if w == 0.0 {
                        continue;
                    }
                    let p = g[a][c];
                    s[0] += w * p[0];
                    s[1] += w * p[1];
                    s[2] += w * p[2];
                    if m.h {
                        s[3] += w * p[3];
                    }
                }
            }
            b[i][j] = s;
        }
    }
    let lim = |v: usize| -> P4 {
        match limits {
            Some(l) => l[v].unwrap_or([f64::NAN; 4]),
            None => limit_mask(m, t, v),
        }
    };
    const CORN: [[usize; 6]; 4] = [[0, 0, 1, 0, 0, 1], [3, 0, 2, 0, 3, 1], [3, 3, 3, 2, 2, 3], [0, 3, 0, 2, 1, 3]];
    let mut exact = true;
    for (k, &v) in f.iter().enumerate() {
        let [ci, cj, ai, aj, bi, bj] = CORN[k];
        b[ci][cj] = lim(v);
        if regular_corner(m, t, fi, v) {
            continue;
        }
        exact = false;
        let s = sharp_at(t, v, true);
        if s.len() >= 2 || is_corner(m, t, v, &s) {
            continue;
        }
        let Some(n) = tangent_normal(m, t, v) else { continue };
        let flat = |p: V3, c: V3| V::sub(p, V::mul(n, V::dot(V::sub(p, c), n)));
        for (i, j) in [(ai, aj), (bi, bj)] {
            if !m.h {
                let q = flat([b[i][j][0], b[i][j][1], b[i][j][2]], [b[ci][cj][0], b[ci][cj][1], b[ci][cj][2]]);
                b[i][j] = [q[0], q[1], q[2], 0.0];
                continue;
            }
            let w = b[i][j][3];
            let q = flat(deh(b[i][j]), deh(b[ci][cj]));
            b[i][j] = [q[0] * w, q[1] * w, q[2] * w, w];
        }
    }
    Ok((b, exact))
}

/// `conversionLevel(form, level)`: the refinement level a conversion needs; `level` may ask for more (at most 4).
pub fn conversion_level(form: &Form, level: Option<f64>) -> f64 {
    let wmax = form.creases.iter().fold(0.0f64, |a, c| a.max(if c.2 >= SHARP { 0.0 } else { c.2 }));
    let non_quad = form.faces.iter().any(|f| f.len() != 4);
    let mut need = (if non_quad { 1.0f64 } else { 0.0 }).max((wmax - 1e-12).ceil());
    match level {
        None => {
            let m = mesh_of(form);
            let t = topo(&m);
            if need == 0.0 && m.f.iter().enumerate().any(|(fi, f)| f.iter().any(|&v| !regular_corner(&m, &t, fi, v))) {
                need = 1.0;
            }
            need.min(4.0)
        }
        Some(l) => 4.0f64.min(need.max(js::round(l))),
    }
}

/// `refine(form, k, { track })`: refine k times; `track` refines each root face's parameter square alongside.
pub fn refine(form: &Form, k: f64, track: bool) -> Mesh {
    let mut m = mesh_of(form);
    if track {
        m.track = Some(
            m.f.iter()
                .enumerate()
                .map(|(i, f)| Track {
                    root: i,
                    uv: if f.len() == 4 {
                        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
                    } else {
                        f.iter().map(|_| [f64::NAN, f64::NAN]).collect()
                    },
                })
                .collect(),
        );
    }
    let mut i = 0.0;
    while i < k {
        let tr = m.track.clone();
        m = subdivide(&m, tr.as_ref());
        i += 1.0;
    }
    m
}

#[derive(Clone, Debug)]
pub struct Patch {
    pub b: Net,
    pub exact: bool,
    pub root: usize,
    pub uv: Vec<[f64; 2]>,
}
#[derive(Clone, Debug)]
pub struct PatchSet {
    pub level: f64,
    pub patches: Vec<Patch>,
    pub exact: usize,
    pub approx: usize,
    pub irregular: usize,
    pub mesh: Mesh,
    pub topo: Topo,
}
/// `patches(form, { level })`.
pub fn patches(form: &Form, level: Option<f64>) -> R<PatchSet> {
    if !form.indices_ok() {
        return fail("form.file.face", &[]);
    }
    if form.faces.is_empty() {
        return fail("form.err.no_faces", &[]);
    }
    let k = conversion_level(form, level);
    let m = refine(form, k, true);
    let t = topo(&m);
    let limits: Vec<Option<P4>> = (0..m.p.len()).map(|v| if t.ve[v].is_empty() { None } else { Some(limit_mask(&m, &t, v)) }).collect();
    let mut out = Vec::new();
    let mut exact = 0;
    let mut irregular: HashSet<usize> = HashSet::new();
    let tr = m.track.clone().unwrap_or_default();
    for (fi, f) in m.f.iter().enumerate() {
        let (b, ex) = quad_patch(&m, &t, fi, Some(&limits))?;
        if ex {
            exact += 1;
        } else {
            for &v in f {
                if !regular_corner(&m, &t, fi, v) {
                    irregular.insert(v);
                }
            }
        }
        out.push(Patch { b, exact: ex, root: tr[fi].root, uv: tr[fi].uv.clone() });
    }
    let approx = out.len() - exact;
    Ok(PatchSet { level: k, patches: out, exact, approx, irregular: irregular.len(), mesh: m, topo: t })
}

/// `patchReport(pr, n)`: the largest gap and normal angle (degrees) across shared edges, overall and between exact patches.
pub fn patch_report(pr: &PatchSet, n: usize) -> (f64, f64, f64) {
    let m = &pr.mesh;
    let h = m.h;
    let side = |k: usize, s: f64| -> (f64, f64) {
        match k {
            0 => (s, 0.0),
            1 => (1.0, s),
            2 => (1.0 - s, 1.0),
            _ => (0.0, 1.0 - s),
        }
    };
    let (mut gap, mut deg, mut deg_exact) = (0.0f64, 0.0f64, 0.0f64);
    for e in &pr.topo.edges {
        if e.f.len() != 2 {
            continue;
        }
        let (f0, f1) = (e.f[0], e.f[1]);
        let find = |f: &Vec<usize>| f.iter().enumerate().position(|(i, &v)| ek(v, f[(i + 1) % 4]) == e.key).unwrap_or(0);
        let k0 = find(&m.f[f0]);
        let k1 = find(&m.f[f1]);
        let sharp = e.w > 0.0;
        for i in 0..=n {
            let s = i as f64 / n as f64;
            let (u0, v0) = side(k0, s);
            let (u1, v1) = side(k1, 1.0 - s);
            let p0 = eval_patch(&pr.patches[f0].b, h, u0, v0);
            let p1 = eval_patch(&pr.patches[f1].b, h, u1, v1);
            gap = gap.max(V::len(V::sub(p0, p1)));
            if sharp {
                continue;
            }
            let n0 = patch_normal(&pr.patches[f0].b, h, u0, v0);
            let n1 = patch_normal(&pr.patches[f1].b, h, u1, v1);
            let a = js::acos(V::dot(n0, n1).clamp(-1.0, 1.0)) * 180.0 / core::f64::consts::PI;
            if !a.is_finite() {
                continue;
            }
            deg = deg.max(a);
            if pr.patches[f0].exact && pr.patches[f1].exact {
                deg_exact = deg_exact.max(a);
            }
        }
    }
    (gap, deg, deg_exact)
}

/// `limitSamples(form, k, extra)`: `(face, uv, p)` of the exact limit positions at dyadic parameters.
pub fn limit_samples(form: &Form, k: f64, extra: usize) -> Vec<(usize, [f64; 2], V3)> {
    let m0 = refine(form, k, false);
    let mut m = m0.clone();
    m.track =
        Some(m0.f.iter().enumerate().map(|(i, _)| Track { root: i, uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] }).collect());
    for _ in 0..extra {
        let tr = m.track.clone();
        m = subdivide(&m, tr.as_ref());
    }
    let t = topo(&m);
    let tr = m.track.clone().unwrap_or_default();
    let mut out = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for (fi, f) in m.f.iter().enumerate() {
        for (c, &v) in f.iter().enumerate() {
            let (root, uv) = (tr[fi].root, &tr[fi].uv);
            if !seen.insert((root, v)) {
                continue;
            }
            out.push((root, uv[c], limit_point(&m, &t, v)));
        }
    }
    out
}

/// `limitMesh(form, level)`: positions (3 per point), indices and the cage face of each triangle.
pub fn limit_mesh(form: &Form, level: f64) -> (Vec<f32>, Vec<u32>, Vec<usize>) {
    if form.faces.is_empty() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let m = refine(form, 1.0f64.max(level), true);
    let t = topo(&m);
    let mut positions = vec![0.0f32; m.p.len() * 3];
    for v in 0..m.p.len() {
        if t.ve[v].is_empty() {
            continue;
        }
        let p = limit_point(&m, &t, v);
        for k in 0..3 {
            positions[v * 3 + k] = p[k] as f32;
        }
    }
    let tr = m.track.clone().unwrap_or_default();
    let (mut idx, mut tri_face) = (Vec::new(), Vec::new());
    for (fi, f) in m.f.iter().enumerate() {
        for k in [0usize, 1, 2, 0, 2, 3] {
            idx.push(f[k] as u32);
        }
        tri_face.push(tr[fi].root);
        tri_face.push(tr[fi].root);
    }
    (positions, idx, tri_face)
}

#[derive(Clone, Debug, PartialEq)]
pub struct CageEdge {
    pub a: usize,
    pub b: usize,
    pub key: EKey,
    pub w: f64,
    pub boundary: bool,
}
/// `cageEdges(form)`: the cage's edges for drawing.
pub fn cage_edges(form: &Form) -> Vec<CageEdge> {
    let t = topo(&mesh_of(form));
    t.edges
        .iter()
        .map(|e| CageEdge {
            a: e.a,
            b: e.b,
            key: e.key,
            w: if e.f.len() < 2 {
                0.0
            } else if e.w == f64::INFINITY {
                SHARP
            } else {
                e.w
            },
            boundary: e.f.len() < 2,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormStats {
    pub verts: usize,
    pub faces: usize,
    pub edges: usize,
    pub boundary: usize,
    pub non_quads: usize,
    pub extraordinary: usize,
    pub closed: bool,
}
/// `formStats(form)`.
pub fn form_stats(form: &Form) -> FormStats {
    let m = mesh_of(form);
    let t = topo(&m);
    let boundary = t.edges.iter().filter(|e| e.f.len() < 2).count();
    let mut ev = 0;
    for (v, ks) in t.ve.iter().enumerate() {
        if ks.is_empty() {
            continue;
        }
        if sharp_at(&t, v, true).is_empty() && ks.len() != 4 {
            ev += 1;
        }
    }
    FormStats {
        verts: form.verts.len(),
        faces: form.faces.len(),
        edges: t.edges.len(),
        boundary,
        non_quads: form.faces.iter().filter(|f| f.len() != 4).count(),
        extraordinary: ev,
        closed: boundary == 0 && !form.faces.is_empty(),
    }
}

// ---------------------------------------------------------------- primitives (Y up, outward CCW faces)

/// `fromQuads(verts, faces)`.
pub fn from_quads(verts: Vec<V3>, faces: Vec<Vec<usize>>) -> Form {
    Form { verts, faces, ..empty_form() }
}
/// `Math.max(lo, Math.min(hi, Math.round(x)))`; `None` for NaN (the JS loops over a NaN count run no time).
fn rclamp(x: f64, lo: usize, hi: usize) -> Option<usize> {
    let r = js::round(x);
    if r.is_nan() { None } else { Some(r.clamp(lo as f64, hi as f64) as usize) }
}
/// `box(nx, ny, nz, sx, sy, sz)` as a typed cage (`form::box_form` gives its JSON).
pub fn box_cage(nx: f64, ny: f64, nz: f64, sx: f64, sy: f64, sz: f64) -> Form {
    Form::from_value(&crate::form::box_form(nx, ny, nz, sx, sy, sz)).unwrap_or_else(empty_form)
}
/// `plane(n, m, w, d)`: an open plane of n x m faces, w (X) x d (Z), facing +Y.
pub fn plane(n: f64, m: f64, w: f64, d: f64) -> Form {
    let (Some(n), Some(m)) = (rclamp(n, 1, 64), rclamp(m, 1, 64)) else { return empty_form() };
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for i in 0..=n {
        for j in 0..=m {
            verts.push([(j as f64 / m as f64 - 0.5) * w, 0.0, (i as f64 / n as f64 - 0.5) * d]);
        }
    }
    let id = |i: usize, j: usize| i * (m + 1) + j;
    for i in 0..n {
        for j in 0..m {
            faces.push(vec![id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
        }
    }
    from_quads(verts, faces)
}
/// `cylinder(n, m, r, h, caps)`: about Y, n around, m up, centred.
pub fn cylinder(n: f64, m: f64, r: f64, h: f64, caps: bool) -> R<Form> {
    let (Some(n), Some(m)) = (rclamp(n, 3, 64), rclamp(m, 1, 64)) else {
        // the loops run no time; the caps are `[...Array(NaN).keys()]`
        return if caps { Err("Invalid array length".to_string()) } else { Ok(empty_form()) };
    };
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for j in 0..=m {
        for i in 0..n {
            let a = 2.0 * core::f64::consts::PI * i as f64 / n as f64;
            verts.push([r * js::cos(a), (j as f64 / m as f64 - 0.5) * h, r * js::sin(a)]);
        }
    }
    let id = |i: usize, j: usize| j * n + (i % n);
    for j in 0..m {
        for i in 0..n {
            faces.push(vec![id(i, j), id(i, j + 1), id(i + 1, j + 1), id(i + 1, j)]);
        }
    }
    if caps {
        faces.push((0..n).map(|i| id(i, 0)).collect());
        faces.push((0..n).map(|i| id(n - 1 - i, m)).collect());
    }
    Ok(from_quads(verts, faces))
}
/// `torus(n, m, R, r)`: about Y; every vertex is regular.
pub fn torus(n: f64, m: f64, big: f64, r: f64) -> Form {
    let (Some(n), Some(m)) = (rclamp(n, 3, 64), rclamp(m, 3, 64)) else { return empty_form() };
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for i in 0..n {
        for j in 0..m {
            let a = 2.0 * core::f64::consts::PI * i as f64 / n as f64;
            let b = 2.0 * core::f64::consts::PI * j as f64 / m as f64;
            verts.push([(big + r * js::cos(b)) * js::cos(a), r * js::sin(b), (big + r * js::cos(b)) * js::sin(a)]);
        }
    }
    let id = |i: usize, j: usize| (i % n) * m + (j % m);
    for i in 0..n {
        for j in 0..m {
            faces.push(vec![id(i, j), id(i, j + 1), id(i + 1, j + 1), id(i + 1, j)]);
        }
    }
    from_quads(verts, faces)
}
/// `sphere(n, r, fit)`: a quadball.
pub fn sphere(n: f64, r: f64, fit: bool) -> Form {
    let mut f = box_cage(n, n, n, 2.0, 2.0, 2.0);
    f.verts = f.verts.iter().map(|p| V::mul(V::norm(*p), r)).collect();
    if fit { fit_to(&f, &|p| V::mul(V::norm(p), r), 400) } else { f }
}
/// `torusFitted(n, m, R, r)`: the torus with its cage fitted so the limit points lie on the true torus.
pub fn torus_fitted(n: f64, m: f64, big: f64, r: f64) -> Form {
    let proj = |p: V3| {
        let q = [p[0], 0.0, p[2]];
        let c = V::mul(V::norm(q), big);
        V::add(c, V::mul(V::norm(V::sub(p, c)), r))
    };
    fit_to(&torus(n, m, big, r), &proj, 400)
}
/// `fitTo(form, proj, rounds)`: move cage vertices so their limit points land on a target surface.
pub fn fit_to(form: &Form, proj: &dyn Fn(V3) -> V3, rounds: usize) -> Form {
    let mut f = form.cloned();
    for _ in 0..rounds {
        let m = subdivide(&mesh_of(&f), None);
        let t = topo(&m);
        let mut worst: f64 = 0.0;
        f.verts = f
            .verts
            .iter()
            .enumerate()
            .map(|(v, p)| {
                let l = limit_point(&m, &t, v);
                let d = V::sub(proj(l), l);
                worst = worst.max(V::len(d));
                V::add(*p, d)
            })
            .collect();
        if worst < 1e-12 * size_of(&f) {
            break;
        }
    }
    f
}

#[allow(unused)]
fn _m4(_: &M4) {}
