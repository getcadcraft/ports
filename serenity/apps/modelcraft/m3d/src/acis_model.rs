//! acis/model.js — the records of `tokens.js` → bodies, lumps, shells, faces, loops, coedges, edges, vertices and the
//! geometry they sit on (cc-acis, docs/ACIS-READER.md § 4). Ported from `modelcraft-0.17.0/app/acis/model.js` (shipped
//! unchanged by CadCraft, ModelCraft and PartCraft).
//!
//! `decode(tok)` gives the [`Dec`] that [`crate::acis_tess::tessellate`] runs on. The JS decodes a record when something
//! points at it and caches it; no decoder ever calls another, so decoding every record up front gives the same answers
//! (a record of the wrong kind or with unreadable fields is `None`, the caller counts it).
//!
//! A B-spline comes back as [`Bs3`] (`ctrl` are `[x, y, z, w]`, u-major for surfaces); the closure words the JS keeps
//! (`closedU`, `closedV`) nothing reads and `Bs3` has no field for them.

use crate::acis_geom::{AcisCurve, AcisSurface, Bs3};
use crate::acis_tess::{BodyRec, CoedgeRec, Dec, EdgeRec, FaceRec, Geo, LoopRec, LumpRec, ShellRec, SubshellRec, TransformRec, VertexRec};
use crate::acis_tokens::{Field, Tokens};
use crate::js;

type V3 = [f64; 3];

/// a reader over one record's fields (the JS `Cur`)
#[derive(Clone, Debug)]
pub struct Cur<'a> {
    pub f: &'a [Field],
    pub i: usize,
    pub bad: bool,
}

fn is_true_word(s: &str) -> bool {
    matches!(s, "reversed" | "double" | "in" | "reverse_v" | "reverse_u" | "T" | "TRUE" | "true" | "rotate" | "reflect" | "shear")
}
fn is_false_word(s: &str) -> bool {
    matches!(
        s,
        "forward" | "single" | "out" | "forward_v" | "forward_u" | "F" | "FALSE" | "false" | "no_rotate" | "no_reflect" | "no_shear"
    )
}

impl<'a> Cur<'a> {
    pub fn new(f: &'a [Field], at: usize) -> Cur<'a> {
        Cur { f, i: at, bad: false }
    }
    pub fn done(&self) -> bool {
        self.i >= self.f.len()
    }
    pub fn peek(&self) -> Option<&'a Field> {
        self.f.get(self.i)
    }
    pub fn next(&mut self) -> Option<&'a Field> {
        match self.f.get(self.i) {
            Some(v) => {
                self.i += 1;
                Some(v)
            }
            None => {
                self.bad = true;
                None
            }
        }
    }
    pub fn ptr(&mut self) -> i64 {
        match self.next() {
            Some(Field::Ptr(i)) => *i,
            _ => {
                self.bad = true;
                -1
            }
        }
    }
    pub fn is_ptr(&self) -> bool {
        matches!(self.peek(), Some(Field::Ptr(_)))
    }
    pub fn is_num(&self) -> bool {
        matches!(self.peek(), Some(Field::Num(_)))
    }
    pub fn num(&mut self) -> f64 {
        match self.next() {
            Some(Field::Num(v)) if v.is_finite() && v.abs() < 1e12 => *v,
            _ => {
                self.bad = true;
                0.0
            }
        }
    }
    pub fn int(&mut self) -> f64 {
        let v = self.num();
        if !js::is_integer(v) {
            self.bad = true;
        }
        v
    }
    /// a SAB position / vector, or three numbers
    pub fn vec(&mut self) -> V3 {
        if let Some(Field::Vec3(v)) = self.peek() {
            self.i += 1;
            if !v.iter().all(|x| x.is_finite() && x.abs() < 1e12) {
                self.bad = true;
            }
            return *v;
        }
        let x = self.num();
        let y = self.num();
        let z = self.num();
        [x, y, z]
    }
    pub fn has_vec(&self) -> bool {
        matches!(self.peek(), Some(Field::Vec3(_)) | Some(Field::Num(_)))
    }
    pub fn word(&mut self) -> String {
        match self.next() {
            Some(Field::Str(s)) => s.clone(),
            _ => {
                self.bad = true;
                String::new()
            }
        }
    }
    /// a logical: true for reversed / double / in / reverse_v / T / 1, false for the others (docs § 3)
    pub fn logical(&mut self) -> bool {
        match self.next() {
            Some(Field::Bool(b)) => *b,
            Some(Field::Num(v)) => *v != 0.0,
            Some(Field::Str(s)) if is_true_word(s) => true,
            Some(Field::Str(s)) if is_false_word(s) => false,
            _ => {
                self.bad = true;
                false
            }
        }
    }
    /// an interval end: None when unbounded
    pub fn end(&mut self) -> Option<f64> {
        match self.next() {
            Some(Field::Str(s)) if s == "I" => None,
            Some(Field::Bool(false)) => None,
            Some(Field::Str(s)) if s == "F" => Some(self.num()),
            Some(Field::Bool(true)) => Some(self.num()),
            // old files: the number alone
            Some(Field::Num(v)) => Some(*v),
            _ => {
                self.bad = true;
                None
            }
        }
    }
    pub fn interval(&mut self) -> [Option<f64>; 2] {
        let a = self.end();
        let b = self.end();
        [a, b]
    }
    /// a string a SAB stores tagged and a SAT as a word or @-string
    pub fn str_(&mut self) -> String {
        match self.next() {
            Some(Field::Str(s)) => s.clone(),
            _ => String::new(),
        }
    }
}

/// what `subtype()` gives: the subtype's name and its B-spline (None when it does not read)
struct Sub {
    name: String,
    bs: Option<Bs3>,
}

/// `decode(tok)`: the bodies of a token list and every record decoded (`Dec`).
pub fn decode(tok: &Tokens) -> Dec {
    let recs = &tok.records;
    let ver = tok.version;
    let d = Decoder { tok, ver };
    let mut dec =
        Dec { records: Vec::with_capacity(recs.len()), objs: Vec::with_capacity(recs.len()), bodies: Vec::new(), resabs: Some(tok.resabs) };
    for (i, r) in recs.iter().enumerate() {
        dec.records.push(Some(r.name.clone()));
        dec.objs.push(if r.name.is_empty() { None } else { d.make(i, r.name.as_str(), &r.f) });
    }
    // bodies: every record named body, in file order (top-level entities come first [SAT § Entity Records])
    for (i, r) in recs.iter().enumerate() {
        if r.name == "body" {
            if let Some(Geo::Body(b)) = dec.objs.get(i).and_then(|o| o.as_ref()) {
                dec.bodies.push(b.clone());
            }
        }
    }
    dec
}

struct Decoder<'a> {
    tok: &'a Tokens,
    ver: i64,
}

impl Decoder<'_> {
    /// ENTITY data (docs § 4): attribute pointer; from 700 the id; from 700 one more pointer (not on attributes or transforms)
    fn ent<'f>(&self, f: &'f [Field]) -> Cur<'f> {
        let mut c = Cur::new(f, 0);
        c.ptr();
        if self.ver >= 700 {
            if c.is_num() {
                c.int();
            }
            if c.is_ptr() {
                c.ptr();
            }
        }
        c
    }

    fn make(&self, i: usize, name: &str, f: &[Field]) -> Option<Geo> {
        let leaf = name.rsplit('-').next().unwrap_or("");
        let ii = i as i64;
        match leaf {
            "body" => {
                let mut c = self.ent(f);
                let lump = c.ptr();
                let wire = c.ptr();
                let tr = c.ptr();
                if c.bad { None } else { Some(Geo::Body(BodyRec { i: ii, lump, wire, transform: tr })) }
            }
            "lump" => {
                let mut c = self.ent(f);
                let next = c.ptr();
                let shell = c.ptr();
                if c.bad { None } else { Some(Geo::Lump(LumpRec { next, shell })) }
            }
            "shell" => {
                let mut c = self.ent(f);
                let next = c.ptr();
                let subshell = c.ptr();
                let face = c.ptr();
                let wire = if c.is_ptr() { c.ptr() } else { -1 };
                if c.bad { None } else { Some(Geo::Shell(ShellRec { next, subshell, face, wire })) }
            }
            "subshell" => {
                let mut c = self.ent(f);
                let parent = c.ptr();
                let sibling = c.ptr();
                let child = c.ptr();
                let face = c.ptr();
                if c.bad { None } else { Some(Geo::Subshell(SubshellRec { parent, sibling, child, face })) }
            }
            "face" => {
                let mut c = self.ent(f);
                let next = c.ptr();
                let loop_ = c.ptr();
                let shell = c.ptr();
                let subshell = c.ptr();
                let surface = c.ptr();
                let reversed = c.logical();
                let double = if c.done() { false } else { c.logical() };
                if c.bad { None } else { Some(Geo::Face(FaceRec { next, loop_, shell, subshell, surface, reversed, double })) }
            }
            "loop" => {
                let mut c = self.ent(f);
                let next = c.ptr();
                let coedge = c.ptr();
                let face = c.ptr();
                if c.bad { None } else { Some(Geo::Loop(LoopRec { next, coedge, face })) }
            }
            "coedge" => {
                let mut c = self.ent(f);
                let next = c.ptr();
                let prev = c.ptr();
                let partner = c.ptr();
                let edge = c.ptr();
                let reversed = c.logical();
                let owner = c.ptr();
                if c.bad { None } else { Some(Geo::Coedge(CoedgeRec { next, prev, partner, edge, reversed, owner })) }
            }
            "edge" => {
                let mut c = self.ent(f);
                let v0 = c.ptr();
                // from 700 (spec gap)
                let t0 = if c.is_num() { Some(c.num()) } else { None };
                let v1 = c.ptr();
                let t1 = if c.is_num() { Some(c.num()) } else { None };
                let coedge = c.ptr();
                let curve = c.ptr();
                let reversed = if c.done() { false } else { c.logical() };
                if c.bad { None } else { Some(Geo::Edge(EdgeRec { v0, v1, t0, t1, coedge, curve, reversed })) }
            }
            "vertex" => {
                let mut c = self.ent(f);
                let edge = c.ptr();
                // from 21200 (spec gap)
                if c.is_num() {
                    c.int();
                }
                let point = c.ptr();
                if c.bad { None } else { Some(Geo::Vertex(VertexRec { edge, point })) }
            }
            "point" => {
                let mut c = self.ent(f);
                let p = c.vec();
                if c.bad { None } else { Some(Geo::Point(p)) }
            }
            "transform" => self.transform(f),
            "surface" => self.surface(name, f),
            "curve" => self.curve(name, f),
            _ => Some(Geo::Other { kind: leaf.to_string(), name: name.to_string() }),
        }
    }

    /// attribute pointer, (700+: the id), then 12 reals (3 rows, translation) and the scale, then three words: the numbers
    /// are counted, so the id is the one too many
    fn transform(&self, f: &[Field]) -> Option<Geo> {
        let mut c = Cur::new(f, 0);
        c.ptr();
        if c.is_ptr() {
            c.ptr();
        }
        let mut nums: Vec<f64> = Vec::new();
        while !c.done() && c.has_vec() {
            match c.next() {
                Some(Field::Vec3(v)) => nums.extend_from_slice(v),
                Some(Field::Num(x)) => nums.push(*x),
                _ => {}
            }
        }
        if self.ver >= 700 && nums.len() >= 14 {
            nums.remove(0);
        }
        if nums.len() < 12 || !nums.iter().all(|x| x.is_finite() && x.abs() < 1e12) {
            return None;
        }
        let n = |i: usize| nums.get(i).copied().unwrap_or(0.0);
        let s = if nums.len() >= 13 { n(12) } else { 1.0 };
        if !(s.abs() > 1e-12) {
            return None;
        }
        Some(Geo::Transform(TransformRec {
            rows: [[n(0), n(1), n(2)], [n(3), n(4), n(5)], [n(6), n(7), n(8)]],
            t: [n(9), n(10), n(11)],
            s,
        }))
    }

    fn surface(&self, name: &str, f: &[Field]) -> Option<Geo> {
        let ty = name.split('-').next().unwrap_or("");
        let mut c = self.ent(f);
        let s = match ty {
            "plane" => {
                let root = c.vec();
                let normal = c.vec();
                let udir = if c.has_vec() { Some(c.vec()) } else { None };
                let reverse_v = if c.done() { false } else { c.logical() };
                if c.bad {
                    return None;
                }
                AcisSurface::Plane { root, normal, udir, reverse_v }
            }
            "cone" => {
                let centre = c.vec();
                let normal = c.vec();
                let major = c.vec();
                let ratio = c.num();
                c.interval();
                let sin = c.num();
                let cos = c.num();
                // CONE_SCALING_VERSION 4.0 (absent in [SAT]'s own 4.0 example)
                let u_scale = if c.is_num() { Some(c.num()) } else { None };
                let reverse_u = if c.done() { false } else { c.logical() };
                if c.bad {
                    return None;
                }
                AcisSurface::Cone { centre, normal, major, ratio, sin, cos, u_scale, reverse_u }
            }
            "sphere" => {
                let centre = c.vec();
                let radius = c.num();
                let (mut origin, mut pole) = (None, None);
                if c.has_vec() {
                    // spec gap: uv origin and pole
                    origin = Some(c.vec());
                    pole = Some(c.vec());
                }
                let reverse_v = if c.done() { false } else { c.logical() };
                if c.bad {
                    return None;
                }
                AcisSurface::Sphere { centre, radius, origin, pole, reverse_v }
            }
            "torus" => {
                let centre = c.vec();
                let normal = c.vec();
                let major = c.num();
                let minor = c.num();
                let origin = if c.has_vec() { Some(c.vec()) } else { None };
                let reverse_v = if c.done() { false } else { c.logical() };
                if c.bad {
                    return None;
                }
                AcisSurface::Torus { centre, normal, major, minor, origin, reverse_v }
            }
            "spline" => {
                let reversed = c.logical();
                let sub = self.subtype(&mut c, false, 0);
                if c.bad {
                    return None;
                }
                let bs = if sub.name == "exactsur" { sub.bs } else { None };
                AcisSurface::Spline { reversed, bs, subtype: sub.name }
            }
            _ => AcisSurface::Other { name: name.to_string() },
        };
        Some(Geo::Surface(s))
    }

    fn curve(&self, name: &str, f: &[Field]) -> Option<Geo> {
        let ty = name.split('-').next().unwrap_or("");
        let mut c = self.ent(f);
        let s = match ty {
            "straight" => {
                let root = c.vec();
                let dir = c.vec();
                if c.bad {
                    return None;
                }
                AcisCurve::Straight { root, dir }
            }
            "ellipse" => {
                let centre = c.vec();
                let normal = c.vec();
                let major = c.vec();
                let ratio = c.num();
                if c.bad {
                    return None;
                }
                AcisCurve::Ellipse { centre, normal, major, ratio }
            }
            "intcurve" => {
                let reversed = c.logical();
                let sub = self.subtype(&mut c, true, 0);
                if c.bad {
                    return None;
                }
                AcisCurve::Intcurve { reversed, bs: sub.bs, subtype: sub.name }
            }
            _ => AcisCurve::Other { name: name.to_string() },
        };
        Some(Geo::Curve(s))
    }

    /// `{ name <B-spline> … }` or `{ ref n }` → name and B-spline (None when the data does not start with nubs/nurbs or
    /// does not read). The cursor ends after the subtype's CLOSE.
    fn subtype(&self, c: &mut Cur<'_>, is_curve: bool, depth: usize) -> Sub {
        if !matches!(c.next(), Some(Field::Open(_))) {
            c.bad = true;
            return Sub { name: String::new(), bs: None };
        }
        let is_ref = matches!(c.peek(), Some(Field::Str(s)) if s == "ref");
        let name = if is_ref {
            c.next();
            "ref".to_string()
        } else {
            c.word()
        };
        let mut res = Sub { name: name.clone(), bs: None };
        if name == "ref" {
            let n = c.int();
            let st = if n >= 0.0 && js::is_integer(n) { self.tok.subtypes.get(n as usize) } else { None };
            if let Some(st) = st {
                if depth < 8 && st.rec >= 0 {
                    if let Some(r) = self.tok.records.get(st.rec as usize) {
                        let mut inner = Cur::new(&r.f, st.at);
                        res = self.subtype(&mut inner, is_curve, depth + 1);
                    }
                }
            }
        } else {
            let save = c.i;
            res.bs = read_bs(c, is_curve);
            if c.bad {
                res.bs = None;
                c.bad = false;
            }
            c.i = save;
        }
        // to the matching CLOSE
        let mut d = 1i64;
        while !c.done() && d > 0 {
            match c.next() {
                Some(Field::Open(_)) => d += 1,
                Some(Field::Close) => d -= 1,
                _ => {}
            }
        }
        if d != 0 {
            c.bad = true;
        }
        res
    }
}

/// A bs3_surface / bs3_curve [SAT Table 2-1; R10]: nubs|nurbs, degree(s), closure(s), (surfaces: singularities), knot
/// count(s), knots with multiplicities, control points (+ weights), fit tolerance … → [`Bs3`], or None for "nullbs" / not a
/// B-spline. Spec gap: control points per direction = Σ multiplicities − degree + 1 (end knots stored with multiplicity =
/// degree); checked against the edges by the caller.
pub fn read_bs(c: &mut Cur<'_>, is_curve: bool) -> Option<Bs3> {
    let rational = match c.peek() {
        Some(Field::Str(s)) if s == "nubs" => false,
        Some(Field::Str(s)) if s == "nurbs" => true,
        _ => return None,
    };
    c.next();
    const MAXK: f64 = 100000.0;
    const MAXC: usize = 1_000_000;
    if is_curve {
        let deg = c.int();
        let _closure = c.word();
        let nk = c.int();
        if c.bad || !(1.0..=25.0).contains(&deg) || nk < 2.0 || nk > MAXK {
            return None;
        }
        let deg = deg as usize;
        let knots = read_knots(c, nk as usize, deg)?;
        let n = knots.len() as i64 - deg as i64 - 1;
        if n < deg as i64 + 1 || n as usize > MAXC {
            return None;
        }
        let n = n as usize;
        let mut ctrl = Vec::with_capacity(n);
        for _ in 0..n {
            let p = c.vec();
            let w = if rational { c.num() } else { 1.0 };
            ctrl.push([p[0], p[1], p[2], w]);
        }
        if c.bad {
            return None;
        }
        return Some(Bs3 { rational, deg_u: deg, deg_v: None, knots_u: knots, knots_v: Vec::new(), ctrl, nu: n, nv: 0 });
    }
    let du = c.int();
    let dv = c.int();
    let _cu = c.word();
    let _cv = c.word();
    // singularities
    c.word();
    c.word();
    let nku = c.int();
    let nkv = c.int();
    if c.bad || du < 1.0 || dv < 1.0 || du > 25.0 || dv > 25.0 || nku < 2.0 || nkv < 2.0 || nku > MAXK || nkv > MAXK {
        return None;
    }
    let (du, dv) = (du as usize, dv as usize);
    let ku = read_knots(c, nku as usize, du)?;
    let kv = read_knots(c, nkv as usize, dv)?;
    let nu = ku.len() as i64 - du as i64 - 1;
    let nv = kv.len() as i64 - dv as i64 - 1;
    if nu < du as i64 + 1 || nv < dv as i64 + 1 || (nu as f64) * (nv as f64) > MAXC as f64 {
        return None;
    }
    let (nu, nv) = (nu as usize, nv as usize);
    let mut ctrl = Vec::with_capacity(nu * nv);
    for _ in 0..nu * nv {
        let p = c.vec();
        let w = if rational { c.num() } else { 1.0 };
        ctrl.push([p[0], p[1], p[2], w]);
    }
    if c.bad {
        return None;
    }
    Some(Bs3 { rational, deg_u: du, deg_v: Some(dv), knots_u: ku, knots_v: kv, ctrl, nu, nv })
}

/// n (value, multiplicity) pairs → the full clamped knot vector (one more copy of each end knot: ACIS stores degree)
pub fn read_knots(c: &mut Cur<'_>, n: usize, deg: usize) -> Option<Vec<f64>> {
    let mut ks: Vec<f64> = Vec::new();
    for _ in 0..n {
        let v = c.num();
        let m = c.int();
        if c.bad || m < 1.0 || m > deg as f64 + 1.0 {
            return None;
        }
        if let Some(&last) = ks.last() {
            if v < last {
                return None;
            }
        }
        for _ in 0..m as usize {
            ks.push(v);
        }
        if ks.len() > 2_000_000 {
            return None;
        }
    }
    // clamp: ends to multiplicity deg + 1
    let first = *ks.first()?;
    let last = *ks.last()?;
    let m0 = ks.iter().take_while(|&&x| x == first).count();
    let m1 = ks.iter().rev().take_while(|&&x| x == last).count();
    if m0 == deg {
        ks.insert(0, first);
    }
    if m1 == deg {
        ks.push(last);
    }
    Some(ks)
}
