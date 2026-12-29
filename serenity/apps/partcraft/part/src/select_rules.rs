//! select-rules.js (0.17.0): pick faces and edges of a body by rule ("top", "vertical", "of top and not round"). DOM-free.
//! The body is [`crate::select_chain::Body`]; `select_faces` / `select_edges` give the same references the script reader makes from
//! `face <name>` and `edge <A> <B> [at x, y, z]`. A rule is read again at every rebuild.
//!
//! Differences from the JS, all on input the rebuilds never write: the rule words `constructor`, `toString`, `valueOf`, … are not
//! taken for axes (JS finds them on `Object.prototype`), and a face with neither `at` nor `o`, or an edge with no `faces` array,
//! that the rule has to read is an error here (a TypeError there; the message is "TypeError").

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::select_chain::{Body, Edge, Face, Turns, V3, angle_of as _, dot, is_flat, is_smooth, sub, turn_angles, unit};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

pub const RULE_ANGLE_DEG: f64 = 0.5;
pub const RULE_LENGTH_SHARE: f64 = 1e-6;
fn ang() -> f64 {
    RULE_ANGLE_DEG * std::f64::consts::PI / 180.0
}

pub type RuleResult<T> = Result<T, String>;

fn fail<T>(key: &str, vars: &[(&str, F)]) -> RuleResult<T> {
    Err(t(key, vars))
}

fn axis_vec(a: &str) -> Option<V3> {
    match a {
        "x" => Some([1.0, 0.0, 0.0]),
        "y" => Some([0.0, 1.0, 0.0]),
        "z" => Some([0.0, 0.0, 1.0]),
        _ => None,
    }
}
fn axis_index(a: &str) -> usize {
    match a {
        "x" => 0,
        "y" => 1,
        _ => 2,
    }
}
fn type_error<T>() -> RuleResult<T> {
    Err("TypeError".into())
}

fn norm(v: V3) -> Option<V3> {
    unit(v)
}
fn angle_between(u: V3, v: V3) -> f64 {
    let c = crate::select_chain::cross(u, v);
    js::atan2(js::hypot3(c[0], c[1], c[2]), dot(u, v))
}

// ------------------------------------------------------------------ reading

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    W(String),
    N(f64),
    P(char),
}

fn is_word_start(u: u16) -> bool {
    matches!(u, 0x41..=0x5a | 0x61..=0x7a | 0x5f)
}
fn is_digit(u: u16) -> bool {
    (0x30..=0x39).contains(&u)
}
fn ws(u: u16) -> bool {
    char::from_u32(u32::from(u)).is_some_and(js::is_ws)
}

/// The number literal at `i` (`[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?`): its end, or None.
fn number_at(s: &[u16], i: usize) -> Option<usize> {
    let mut j = i;
    if j < s.len() && (s[j] == 0x2b || s[j] == 0x2d) {
        j += 1;
    }
    let d0 = j;
    while j < s.len() && is_digit(s[j]) {
        j += 1;
    }
    if j > d0 {
        if j < s.len() && s[j] == 0x2e {
            j += 1;
            while j < s.len() && is_digit(s[j]) {
                j += 1;
            }
        }
    } else if j < s.len() && s[j] == 0x2e {
        let k0 = j + 1;
        let mut k = k0;
        while k < s.len() && is_digit(s[k]) {
            k += 1;
        }
        if k == k0 {
            return None;
        }
        j = k;
    } else {
        return None;
    }
    if j < s.len() && (s[j] == 0x65 || s[j] == 0x45) {
        let mut k = j + 1;
        if k < s.len() && (s[k] == 0x2b || s[k] == 0x2d) {
            k += 1;
        }
        let e0 = k;
        while k < s.len() && is_digit(s[k]) {
            k += 1;
        }
        if k > e0 {
            j = k;
        }
    }
    Some(j)
}

/// The rule text as tokens (a word is lower-cased); an unreadable character is a `rule.err.char` error.
pub fn lex(text: &str) -> RuleResult<Vec<Tok>> {
    let s: Vec<u16> = text.encode_utf16().collect();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < s.len() {
        let mut i = pos;
        while i < s.len() && ws(s[i]) {
            i += 1;
        }
        let u = s.get(i).copied();
        let tok = if let Some(u) = u.filter(|u| is_word_start(*u)) {
            let _ = u;
            let mut j = i;
            while j < s.len() && (is_word_start(s[j]) || is_digit(s[j])) {
                j += 1;
            }
            let w = String::from_utf16_lossy(&s[i..j]).to_ascii_lowercase();
            Some((Tok::W(w), j))
        } else if let Some(j) = number_at(&s, i) {
            let lit = String::from_utf16_lossy(&s[i..j]);
            Some((Tok::N(js::str_num(&lit)), j))
        } else if let Some(c) = u.filter(|u| matches!(*u, 0x3d | 0x3c | 0x3e | 0x28 | 0x29 | 0x2b | 0x2d)) {
            Some((Tok::P(char::from(c as u8)), i + 1))
        } else {
            None
        };
        match tok {
            Some((t, j)) => {
                out.push(t);
                pos = j;
            }
            None => {
                let rest = String::from_utf16_lossy(&s[pos..]);
                if js::trim(&rest).is_empty() {
                    break;
                }
                let near = String::from_utf16_lossy(&s[pos..(pos + 12).min(s.len())]);
                return fail("rule.err.char", &[("near", js::trim(&near).into())]);
            }
        }
    }
    Ok(out)
}

const FACE_WORDS: [&str; 11] = ["top", "bottom", "sides", "facing", "flat", "round", "largest", "smallest", "at", "area", "beside"];
const EDGE_WORDS: [&str; 13] =
    ["vertical", "horizontal", "parallel", "round", "straight", "length", "of", "outer", "inner", "convex", "concave", "sharp", "tangent"];

/// One rule word with what it carries (`along`, `axis`/`sign`, a comparison, or the face rule of `beside` / `of`).
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub k: String,
    pub along: Option<String>,
    pub axis: String,
    pub sign: f64,
    /// `<`, `>` or `=`; `'\0'` when there is none.
    pub op: char,
    pub v: f64,
    pub face: Option<Box<Node>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    Not(Box<Node>),
    Leaf(Leaf),
}

fn leaf(k: &str) -> Leaf {
    Leaf { k: k.to_string(), along: None, axis: String::new(), sign: 1.0, op: '\0', v: 0.0, face: None }
}

struct Parser {
    tk: Vec<Tok>,
    i: usize,
}

impl Parser {
    fn near(&self) -> Option<String> {
        // `tk[i] ? (tk[i].w ?? tk[i].n ?? tk[i].p) : ''`, then `near() || the_end` in `expect`: '' and 0 are false
        self.tk.get(self.i).map(|t| match t {
            Tok::W(w) => w.clone(),
            Tok::N(n) => js::num_str(*n),
            Tok::P(c) => c.to_string(),
        })
    }
    fn word(&self, w: &str) -> bool {
        matches!(self.tk.get(self.i), Some(Tok::W(x)) if x == w)
    }
    fn punct(&self, p: char) -> bool {
        matches!(self.tk.get(self.i), Some(Tok::P(x)) if *x == p)
    }
    fn expect<T>(&self, what: &str) -> RuleResult<T> {
        let falsy = match self.tk.get(self.i) {
            None => true,
            Some(Tok::N(n)) => *n == 0.0 || n.is_nan(),
            Some(_) => false,
        };
        let near = if falsy { t("rule.err.the_end", &[]) } else { self.near().unwrap_or_default() };
        fail("rule.err.expected", &[("what", what.into()), ("near", near.into())])
    }
    fn number(&mut self) -> RuleResult<f64> {
        let mut sign = 1.0;
        if self.punct('-') {
            sign = -1.0;
            self.i += 1;
        } else if self.punct('+') {
            self.i += 1;
        }
        match self.tk.get(self.i) {
            Some(Tok::N(n)) => {
                self.i += 1;
                Ok(sign * n)
            }
            _ => self.expect(&t("rule.err.a_number", &[])),
        }
    }
    fn compare(&mut self, what: &str) -> RuleResult<(char, f64)> {
        let op = match self.tk.get(self.i) {
            Some(Tok::P(c)) if matches!(c, '<' | '>' | '=') => *c,
            _ => return self.expect(&t("rule.err.a_compare", &[("what", what.into())])),
        };
        self.i += 1;
        Ok((op, self.number()?))
    }
    fn axis_word(&mut self) -> RuleResult<String> {
        match self.tk.get(self.i) {
            Some(Tok::W(a)) if axis_vec(a).is_some() => {
                let a = a.clone();
                self.i += 1;
                Ok(a)
            }
            _ => self.expect(&t("rule.err.an_axis", &[])),
        }
    }
    fn along(&mut self) -> RuleResult<Option<String>> {
        if self.word("along") {
            self.i += 1;
            return Ok(Some(self.axis_word()?));
        }
        Ok(None)
    }
    fn atom(&mut self, faces: bool) -> RuleResult<Node> {
        let w = match self.tk.get(self.i) {
            Some(Tok::W(w)) => w.clone(),
            _ => return self.expect(&t(if faces { "rule.err.a_face_rule" } else { "rule.err.an_edge_rule" }, &[])),
        };
        let known = if faces { FACE_WORDS.contains(&w.as_str()) } else { EDGE_WORDS.contains(&w.as_str()) };
        if !known {
            return fail(
                "rule.err.unknown_word",
                &[("word", w.as_str().into()), ("kind", t(if faces { "rule.kind.faces" } else { "rule.kind.edges" }, &[]).into())],
            );
        }
        self.i += 1;
        let mut l = leaf(&w);
        if faces {
            match w.as_str() {
                "top" | "bottom" | "sides" => l.along = self.along()?,
                "facing" => {
                    if self.punct('-') {
                        l.sign = -1.0;
                        self.i += 1;
                    } else if self.punct('+') {
                        self.i += 1;
                    }
                    l.axis = self.axis_word()?;
                }
                "beside" => l.face = Some(Box::new(self.unary(true)?)),
                "at" => {
                    l.axis = self.axis_word()?;
                    let (op, v) = self.compare("=")?;
                    if op != '=' {
                        return fail("rule.err.at_equals", &[]);
                    }
                    l.v = v;
                }
                "area" => {
                    let (op, v) = self.compare("area")?;
                    if op == '=' {
                        return fail("rule.err.area_cmp", &[]);
                    }
                    l.op = op;
                    l.v = v;
                }
                _ => {}
            }
            return Ok(Node::Leaf(l));
        }
        match w.as_str() {
            "parallel" => l.axis = self.axis_word()?,
            "length" => {
                let (op, v) = self.compare("length")?;
                if op == '=' {
                    return fail("rule.err.length_cmp", &[]);
                }
                l.op = op;
                l.v = v;
            }
            "round" => {
                if self.word("radius") {
                    self.i += 1;
                    let (op, v) = self.compare("radius")?;
                    l.op = op;
                    l.v = v;
                }
            }
            "sharp" => {
                if self.punct('=') {
                    return fail("rule.err.sharp_cmp", &[]);
                }
                if !(self.punct('<') || self.punct('>')) {
                    l.op = '>';
                    l.v = 30.0;
                } else {
                    let (op, v) = self.compare("sharp")?;
                    if op == '=' {
                        return fail("rule.err.sharp_cmp", &[]);
                    }
                    l.op = op;
                    l.v = v;
                }
            }
            "of" => l.face = Some(Box::new(self.unary(true)?)),
            _ => {}
        }
        Ok(Node::Leaf(l))
    }
    fn primary(&mut self, faces: bool) -> RuleResult<Node> {
        if self.punct('(') {
            self.i += 1;
            let e = self.or(faces)?;
            if !self.punct(')') {
                return self.expect(")");
            }
            self.i += 1;
            return Ok(e);
        }
        self.atom(faces)
    }
    fn unary(&mut self, faces: bool) -> RuleResult<Node> {
        if self.word("not") {
            self.i += 1;
            return Ok(Node::Not(Box::new(self.unary(faces)?)));
        }
        self.primary(faces)
    }
    fn and(&mut self, faces: bool) -> RuleResult<Node> {
        let mut e = self.unary(faces)?;
        while self.word("and") {
            self.i += 1;
            e = Node::And(Box::new(e), Box::new(self.unary(faces)?));
        }
        Ok(e)
    }
    fn or(&mut self, faces: bool) -> RuleResult<Node> {
        let mut e = self.and(faces)?;
        while self.word("or") {
            self.i += 1;
            e = Node::Or(Box::new(e), Box::new(self.and(faces)?));
        }
        Ok(e)
    }
}

/// Text → a tree. `faces` is true for a face rule, false for an edge rule. Errors are the words a person can act on.
pub fn parse_rule(text: &str, faces: bool) -> RuleResult<Node> {
    let tk = lex(text)?;
    if tk.is_empty() {
        return fail("rule.err.empty", &[]);
    }
    let mut p = Parser { tk, i: 0 };
    let tree = p.or(faces)?;
    if p.i < p.tk.len() {
        return fail("rule.err.extra", &[("near", p.near().unwrap_or_default().into())]);
    }
    Ok(tree)
}

// ------------------------------------------------------------------ evaluating

fn size_of(body: &Body) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut put = |p: V3| {
        for k in 0..3 {
            if p[k] < lo[k] {
                lo[k] = p[k];
            }
            if p[k] > hi[k] {
                hi[k] = p[k];
            }
        }
    };
    for e in &body.edges {
        if let Some(a) = e.a {
            put(a);
        }
        if let Some(b) = e.b {
            put(b);
        }
        if let Some(c) = &e.circ {
            for k in 0..3 {
                let mut o = c.c;
                o[k] -= c.r;
                put(o);
                o[k] += 2.0 * c.r;
                put(o);
            }
        }
    }
    for f in &body.faces {
        if let Some(a) = f.at {
            put(a);
        }
    }
    let s = js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
    if s.is_finite() && s > 0.0 { s } else { 1.0 }
}

fn is_round(f: &Face) -> bool {
    f.kind == "cylinder" || f.kind == "cone"
}
fn edge_dir(e: &Edge) -> Option<V3> {
    if e.kind == "line" { norm(sub(e.b?, e.a?)) } else { None }
}
fn edge_len(e: &Edge) -> f64 {
    match e.len {
        Some(l) if l.is_finite() => l,
        _ => match (e.a, e.b) {
            (Some(a), Some(b)) => {
                let d = sub(b, a);
                js::hypot3(d[0], d[1], d[2])
            }
            _ => 0.0,
        },
    }
}
/// |angle| of an undirected line to an axis.
fn line_to_axis(d: V3, ax: V3) -> f64 {
    js::asin(js::min(1.0, js::abs(dot(d, ax))))
}

struct Ctx<'a> {
    body: &'a Body,
    up: &'a str,
    tol_l: f64,
}

fn face_indices(tree: &Node, ctx: &Ctx) -> RuleResult<BTreeSet<usize>> {
    run(tree, ctx.body.faces.len(), &mut |l| face_fn(l, ctx))
}

fn scale3(v: V3, s: f64) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}
fn up_of(ctx: &Ctx, ax: Option<&String>) -> V3 {
    axis_vec(ax.map_or(ctx.up, String::as_str)).unwrap_or([0.0, 1.0, 0.0])
}

/// The answers of one face rule word over every face, in order.
fn face_fn(l: &Leaf, ctx: &Ctx) -> RuleResult<Vec<bool>> {
    let faces = &ctx.body.faces;
    let tol_l = ctx.tol_l;
    match l.k.as_str() {
        "top" | "bottom" => {
            let u = up_of(ctx, l.along.as_ref());
            let s = if l.k == "top" { 1.0 } else { -1.0 };
            let c: Vec<usize> = (0..faces.len())
                .filter(|&i| is_flat(&faces[i]) && angle_between(faces[i].n.unwrap_or([f64::NAN; 3]), scale3(u, s)) <= ang())
                .collect();
            if c.is_empty() {
                return Ok(vec![false; faces.len()]);
            }
            let mut lvl = Vec::new();
            for &i in &c {
                let p = match faces[i].at.or(faces[i].o) {
                    Some(p) => p,
                    None => return type_error(),
                };
                lvl.push(s * dot(p, u));
            }
            let mut best = f64::NEG_INFINITY;
            for v in &lvl {
                best = js::max(best, *v);
            }
            let keep: HashSet<usize> = c.iter().zip(&lvl).filter(|(_, v)| **v >= best - tol_l).map(|(i, _)| *i).collect();
            Ok((0..faces.len()).map(|i| keep.contains(&i)).collect())
        }
        "sides" => {
            let u = up_of(ctx, l.along.as_ref());
            faces
                .iter()
                .map(|f| {
                    if is_flat(f) && js::abs(std::f64::consts::PI / 2.0 - angle_between(f.n.unwrap_or([f64::NAN; 3]), u)) <= ang() {
                        return Ok(true);
                    }
                    if f.kind == "cylinder" {
                        if let Some((_, d)) = f.axis {
                            let nd = match norm(d) {
                                Some(x) => x,
                                None => return type_error(),
                            };
                            return Ok(line_to_axis(nd, u) >= std::f64::consts::PI / 2.0 - ang());
                        }
                    }
                    Ok(false)
                })
                .collect()
        }
        "facing" => {
            let d = scale3(axis_vec(&l.axis).unwrap_or([0.0; 3]), l.sign);
            Ok(faces.iter().map(|f| is_flat(f) && angle_between(f.n.unwrap_or([f64::NAN; 3]), d) <= ang()).collect())
        }
        "flat" => Ok(faces.iter().map(is_flat).collect()),
        "round" => Ok(faces.iter().map(is_round).collect()),
        "largest" | "smallest" => {
            let largest = l.k == "largest";
            let or0 = |a: Option<f64>| match a {
                Some(x) if x != 0.0 && !x.is_nan() => x,
                _ => 0.0,
            };
            let mut best = if largest { f64::NEG_INFINITY } else { f64::INFINITY };
            for f in faces {
                best = if largest { js::max(best, or0(f.area)) } else { js::min(best, f.area.unwrap_or(f64::INFINITY)) };
            }
            let tol = js::abs(best) * 1e-9 + tol_l * tol_l;
            Ok(faces.iter().map(|f| js::abs(or0(f.area) - best) <= tol).collect())
        }
        "at" => {
            let ax = axis_vec(&l.axis).unwrap_or([0.0; 3]);
            let k = axis_index(&l.axis);
            faces
                .iter()
                .map(|f| {
                    if !is_flat(f) {
                        return Ok(false);
                    }
                    let n = f.n.unwrap_or([f64::NAN; 3]);
                    let hit = angle_between(n, ax) <= ang() || angle_between(n, scale3(ax, -1.0)) <= ang();
                    if !hit {
                        return Ok(false);
                    }
                    let p = match f.o.or(f.at) {
                        Some(p) => p,
                        None => return type_error(),
                    };
                    Ok(js::abs(p[k] - l.v) <= tol_l)
                })
                .collect()
        }
        "beside" => {
            let Some(inner) = &l.face else { return type_error() };
            let picked: HashSet<Option<String>> = face_indices(inner, ctx)?.into_iter().map(|i| faces[i].name.clone()).collect();
            let mut near: HashSet<Option<String>> = HashSet::new();
            for e in &ctx.body.edges {
                let Some(f) = &e.faces else { return type_error() };
                let (a, b) = (f.first().cloned().flatten(), f.get(1).cloned().flatten());
                if picked.contains(&a) && !picked.contains(&b) {
                    near.insert(b.clone());
                }
                if picked.contains(&b) && !picked.contains(&a) {
                    near.insert(a.clone());
                }
            }
            Ok(faces.iter().map(|f| near.contains(&f.name)).collect())
        }
        "area" => {
            let area = |f: &Face| match f.area {
                Some(x) if x != 0.0 && !x.is_nan() => x,
                _ => 0.0,
            };
            Ok(faces.iter().map(|f| if l.op == '<' { area(f) < l.v } else { area(f) > l.v }).collect())
        }
        other => fail("rule.err.unknown_word", &[("word", other.into()), ("kind", t("rule.kind.faces", &[]).into())]),
    }
}

/// Each face's edges grouped into loops: the indices of the edges that lie on an inner loop of a face.
pub fn inner_edges(body: &Body, tol_l: f64) -> BTreeSet<usize> {
    let q = js::max(tol_l, 1e-9);
    let key = |p: V3| p.map(|v| js::num_str(js::round(v / q))).join(",");
    let mut order: Vec<Option<String>> = Vec::new();
    let mut by_face: HashMap<Option<String>, Vec<usize>> = HashMap::new();
    for (i, e) in body.edges.iter().enumerate() {
        let Some(f) = &e.faces else { continue };
        let mut seen: Vec<&Option<String>> = Vec::new();
        for n in f {
            if seen.contains(&n) {
                continue;
            }
            seen.push(n);
            if !by_face.contains_key(n) {
                order.push(n.clone());
            }
            by_face.entry(n.clone()).or_default().push(i);
        }
    }
    let mut inner = BTreeSet::new();
    for name in &order {
        let list = &by_face[name];
        let mut par: Vec<usize> = (0..list.len()).collect();
        fn find(par: &mut [usize], mut x: usize) -> usize {
            while par[x] != x {
                par[x] = par[par[x]];
                x = par[x];
            }
            x
        }
        let mut at: HashMap<String, usize> = HashMap::new();
        for (k, &ei) in list.iter().enumerate() {
            let e = &body.edges[ei];
            for p in [e.a, e.b].into_iter().flatten() {
                let kk = key(p);
                if let Some(&o) = at.get(&kk) {
                    let (rk, ro) = (find(&mut par, k), find(&mut par, o));
                    par[rk] = ro;
                } else {
                    at.insert(kk, k);
                }
            }
        }
        struct Loop {
            edges: Vec<usize>,
            lo: V3,
            hi: V3,
        }
        let mut loops: Vec<(usize, Loop)> = Vec::new();
        for (k, &ei) in list.iter().enumerate() {
            let r = find(&mut par, k);
            let pos = match loops.iter().position(|(x, _)| *x == r) {
                Some(p) => p,
                None => {
                    loops.push((r, Loop { edges: vec![], lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] }));
                    loops.len() - 1
                }
            };
            let lp = &mut loops[pos].1;
            lp.edges.push(ei);
            let e = &body.edges[ei];
            let mut pts: Vec<V3> = [e.a, e.b, e.at].into_iter().flatten().collect();
            if let Some(c) = &e.circ {
                for a in 0..3 {
                    let mut o = c.c;
                    o[a] -= c.r;
                    pts.push(o);
                    o[a] += 2.0 * c.r;
                    pts.push(o);
                }
            }
            for p in pts {
                for a in 0..3 {
                    if p[a] < lp.lo[a] {
                        lp.lo[a] = p[a];
                    }
                    if p[a] > lp.hi[a] {
                        lp.hi[a] = p[a];
                    }
                }
            }
        }
        let ext: Vec<f64> = loops.iter().map(|(_, l)| js::hypot3(l.hi[0] - l.lo[0], l.hi[1] - l.lo[1], l.hi[2] - l.lo[2])).collect();
        let big = js::max_of(ext.iter().copied());
        for (k, (_, l)) in loops.iter().enumerate() {
            if ext[k] < big * 0.999 - tol_l {
                inner.extend(l.edges.iter().copied());
            }
        }
    }
    inner
}

struct Sets<'a> {
    ctx: &'a Ctx<'a>,
    inner: Option<BTreeSet<usize>>,
    turns: Option<Turns>,
}

fn edge_faces(e: &Edge) -> RuleResult<&Vec<Option<String>>> {
    match &e.faces {
        Some(f) => Ok(f),
        None => type_error(),
    }
}

fn edge_fn(l: &Leaf, ctx: &Ctx, sets: &mut Sets) -> RuleResult<Vec<bool>> {
    let body = ctx.body;
    let edges = &body.edges;
    let tol_l = ctx.tol_l;
    let upv = axis_vec(ctx.up).unwrap_or([0.0, 1.0, 0.0]);
    match l.k.as_str() {
        "vertical" => {
            Ok(edges.iter().map(|e| edge_dir(e).is_some_and(|d| line_to_axis(d, upv) >= std::f64::consts::PI / 2.0 - ang())).collect())
        }
        "horizontal" => Ok(edges.iter().map(|e| edge_dir(e).is_some_and(|d| line_to_axis(d, upv) <= ang())).collect()),
        "parallel" => {
            let ax = axis_vec(&l.axis).unwrap_or([0.0; 3]);
            Ok(edges.iter().map(|e| edge_dir(e).is_some_and(|d| line_to_axis(d, ax) >= std::f64::consts::PI / 2.0 - ang())).collect())
        }
        "straight" => Ok(edges.iter().map(|e| e.kind == "line").collect()),
        "round" => edges
            .iter()
            .map(|e| {
                if e.kind != "circle" {
                    return Ok(false);
                }
                if l.op == '\0' {
                    return Ok(true);
                }
                let Some(c) = &e.circ else { return fail("rule.err.no_radius", &[]) };
                let r = c.r;
                Ok(if l.op == '=' {
                    js::abs(r - l.v) <= tol_l
                } else if l.op == '<' {
                    r < l.v
                } else {
                    r > l.v
                })
            })
            .collect(),
        "length" => Ok(edges.iter().map(|e| if l.op == '<' { edge_len(e) < l.v } else { edge_len(e) > l.v }).collect()),
        "of" => {
            let Some(inner) = &l.face else { return type_error() };
            let names: HashSet<Option<String>> = face_indices(inner, ctx)?.into_iter().map(|i| body.faces[i].name.clone()).collect();
            edges.iter().map(|e| Ok(edge_faces(e)?.iter().any(|n| names.contains(n)))).collect()
        }
        "sharp" => {
            let turns = sets.turns.get_or_insert_with(|| turn_angles(body));
            Ok((0..edges.len())
                .map(|i| match turns.angles.get(i).copied().flatten() {
                    Some(a) => {
                        if l.op == '<' {
                            a < l.v
                        } else {
                            a > l.v
                        }
                    }
                    None => false,
                })
                .collect())
        }
        "tangent" => {
            let turns = sets.turns.get_or_insert_with(|| turn_angles(body));
            Ok((0..edges.len()).map(|i| is_smooth(turns, i)).collect())
        }
        "inner" | "outer" => {
            let inner = sets.inner.get_or_insert_with(|| inner_edges(body, tol_l));
            let want_inner = l.k == "inner";
            Ok((0..edges.len()).map(|i| inner.contains(&i) == want_inner).collect())
        }
        "convex" | "concave" => {
            let mut by_name: HashMap<&str, &Face> = HashMap::new();
            for f in &body.faces {
                if let Some(n) = &f.name {
                    by_name.insert(n.as_str(), f);
                }
            }
            edges
                .iter()
                .map(|e| {
                    let f = edge_faces(e)?;
                    let look = |k: usize| f.get(k).and_then(|n| n.as_deref()).and_then(|n| by_name.get(n).copied());
                    let (a, b) = (look(0), look(1));
                    let (Some(a), Some(b)) = (a, b) else { return fail("rule.err.no_convex", &[]) };
                    if !is_flat(a) || !is_flat(b) {
                        return fail("rule.err.no_convex", &[]);
                    }
                    let Some(p) = e.at.or(e.a) else { return type_error() };
                    let (Some(bp), Some(ap)) = (b.at.or(b.o), a.at.or(a.o)) else { return type_error() };
                    let s1 = dot(sub(bp, p), a.n.unwrap_or([f64::NAN; 3]));
                    let s2 = dot(sub(ap, p), b.n.unwrap_or([f64::NAN; 3]));
                    let side = if js::abs(s1) >= js::abs(s2) { s1 } else { s2 };
                    if js::abs(side) <= tol_l {
                        return Ok(false);
                    }
                    Ok(if l.k == "convex" { side < 0.0 } else { side > 0.0 })
                })
                .collect()
        }
        other => fail("rule.err.unknown_word", &[("word", other.into()), ("kind", t("rule.kind.edges", &[]).into())]),
    }
}

fn run(tree: &Node, n: usize, test: &mut dyn FnMut(&Leaf) -> RuleResult<Vec<bool>>) -> RuleResult<BTreeSet<usize>> {
    let all: BTreeSet<usize> = (0..n).collect();
    match tree {
        Node::And(a, b) => {
            let (x, y) = (run(a, n, test)?, run(b, n, test)?);
            Ok(x.intersection(&y).copied().collect())
        }
        Node::Or(a, b) => {
            let (x, y) = (run(a, n, test)?, run(b, n, test)?);
            Ok(x.union(&y).copied().collect())
        }
        Node::Not(e) => {
            let x = run(e, n, test)?;
            Ok(all.difference(&x).copied().collect())
        }
        Node::Leaf(l) => {
            let v = test(l)?;
            Ok((0..n).filter(|&i| v.get(i).copied().unwrap_or(false)).collect())
        }
    }
}

/// Options of a rule run: the up axis ("x", "y" or "z"; anything else reads as "y").
#[derive(Debug, Clone, Default)]
pub struct Opts {
    pub up: Option<String>,
}

fn context<'a>(body: &'a Body, opts: &'a Opts) -> Ctx<'a> {
    let up = match opts.up.as_deref() {
        Some(u) if axis_vec(u).is_some() => u,
        _ => "y",
    };
    Ctx { body, up, tol_l: size_of(body) * RULE_LENGTH_SHARE }
}

/// `faceIndicesOf(body, rule, opts)`: positions in `body.faces`, ascending.
pub fn face_indices_of(body: &Body, rule: &str, opts: &Opts) -> RuleResult<Vec<usize>> {
    let ctx = context(body, opts);
    let tree = parse_rule(rule, true)?;
    Ok(face_indices(&tree, &ctx)?.into_iter().collect())
}

/// `edgeIndicesOf(body, rule, opts)`: positions in `body.edges`, ascending.
pub fn edge_indices_of(body: &Body, rule: &str, opts: &Opts) -> RuleResult<Vec<usize>> {
    let ctx = context(body, opts);
    let tree = parse_rule(rule, false)?;
    let mut sets = Sets { ctx: &ctx, inner: None, turns: None };
    let r = run(&tree, body.edges.len(), &mut |l| edge_fn(l, &ctx, &mut sets))?;
    Ok(r.into_iter().collect())
}

/// `faceIndicesOf` on a body in JSON; a body without `faces` / `edges` arrays is the `rule.err.no_body` error.
pub fn face_indices_json(body: &Value, rule: &str, opts: &Opts) -> RuleResult<Vec<usize>> {
    match Body::from_json(body) {
        Some(b) => face_indices_of(&b, rule, opts),
        None => fail("rule.err.no_body", &[]),
    }
}
pub fn edge_indices_json(body: &Value, rule: &str, opts: &Opts) -> RuleResult<Vec<usize>> {
    match Body::from_json(body) {
        Some(b) => edge_indices_of(&b, rule, opts),
        None => fail("rule.err.no_body", &[]),
    }
}

fn at_json(a: Option<V3>) -> Option<Value> {
    a.map(|p| jv::pt3(p))
}

/// The faces a rule picks, as the script reader's face references `[{ name, at? }]`.
pub fn select_faces(body: &Body, rule: &str, opts: &Opts) -> RuleResult<Vec<Value>> {
    Ok(face_indices_of(body, rule, opts)?
        .into_iter()
        .map(|i| {
            let f = &body.faces[i];
            let mut o = serde_json::Map::new();
            o.insert("name".into(), f.name.clone().map_or(Value::Null, Value::String));
            if let Some(a) = at_json(f.at) {
                o.insert("at".into(), a);
            }
            Value::Object(o)
        })
        .collect())
}

/// The edges a rule picks, as the script reader's edge references `[{ faces: [A, B], at? }]`.
pub fn select_edges(body: &Body, rule: &str, opts: &Opts) -> RuleResult<Vec<Value>> {
    let idx = edge_indices_of(body, rule, opts)?;
    let mut out = Vec::new();
    for i in idx {
        let e = &body.edges[i];
        let f = edge_faces(e)?;
        let name = |k: usize| f.get(k).cloned().flatten().map_or(Value::Null, Value::String);
        let mut o = serde_json::Map::new();
        o.insert("faces".into(), Value::Array(vec![name(0), name(1)]));
        if let Some(a) = at_json(e.at) {
            o.insert("at".into(), a);
        }
        out.push(Value::Object(o));
    }
    Ok(out)
}

/// `hasRules(f)`: the feature carries a `edgeRule` or `faceRule` string.
pub fn has_rules(f: &Value) -> bool {
    f.is_object() && (f.get("edgeRule").is_some_and(Value::is_string) || f.get("faceRule").is_some_and(Value::is_string))
}

/// `applyRules(f, body, opts)`: a copy of the feature with the rules' matches added to its own `edges` / `faces`; zero matches is a
/// `rule.err.nothing_edges` / `rule.err.nothing_faces` error.
pub fn apply_rules(f: &Value, body: &Body, opts: &Opts) -> RuleResult<Value> {
    let mut g = f.clone();
    if let Some(rule) = f.get("edgeRule").and_then(Value::as_str) {
        let r = select_edges(body, rule, opts)?;
        if r.is_empty() {
            return fail("rule.err.nothing_edges", &[("rule", rule.into())]);
        }
        let mut all: Vec<Value> = jv::arr(f.get("edges")).to_vec();
        all.extend(r);
        jv::set(&mut g, "edges", Value::Array(all));
    }
    if let Some(rule) = f.get("faceRule").and_then(Value::as_str) {
        let r = select_faces(body, rule, opts)?;
        if r.is_empty() {
            return fail("rule.err.nothing_faces", &[("rule", rule.into())]);
        }
        let mut all: Vec<Value> = jv::arr(f.get("faces")).to_vec();
        all.extend(r);
        jv::set(&mut g, "faces", Value::Array(all));
    }
    Ok(g)
}
