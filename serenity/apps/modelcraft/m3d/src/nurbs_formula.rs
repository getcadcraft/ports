//! nurbs/formula.js — cc-nurbs (MW.424): a small formula reader for the 3-D curve x(t), y(t), z(t). Ported from
//! `modelcraft-v0.17.0/app/nurbs/formula.js` (shipped unchanged by ModelCraft and PartCraft). Typed text is never run as code:
//! a tokenizer and a recursive-descent parser build a tree, and the tree is walked. `compile`, `parse_names`,
//! `clean_formula` and `curve_from_formulas` (the formula fitted to a NURBS curve within a tolerance).

use serde_json::Value;

use crate::js;
use crate::jsmath;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as f;
use crate::nurbs_trim::{Fail, FailVar};
use crate::nurbs_vec as v;

pub const MAX_LEN: usize = 500;
pub const MAX_DEPTH: usize = 40;
pub const MAX_NAMES: usize = 32;
const SAMPLES: usize = 1001;

/// The functions a formula may call: name and number of arguments (`FUNCS`).
pub const FUNCS: [(&str, usize); 14] = [
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("asin", 1),
    ("acos", 1),
    ("atan", 1),
    ("atan2", 2),
    ("sqrt", 1),
    ("abs", 1),
    ("exp", 1),
    ("ln", 1),
    ("log", 1),
    ("min", 2),
    ("max", 2),
];
/// The named constants (`CONSTS`).
pub const CONSTS: [(&str, f64); 2] = [("pi", std::f64::consts::PI), ("e", std::f64::consts::E)];

fn fail_at(code: &'static str, at: usize, text: &str) -> Fail {
    Fail::with(code, vec![("at", FailVar::Num(at as f64)), ("text", FailVar::Text(text.to_string()))])
}

/// `Math.pow` as JS has it (1 ** NaN and 1 ** Infinity are NaN).
fn js_pow(x: f64, y: f64) -> f64 {
    if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) {
        return f64::NAN;
    }
    x.powf(y)
}

fn func(name: &str, a: &[f64]) -> f64 {
    let x = a.first().copied().unwrap_or(f64::NAN);
    let y = a.get(1).copied().unwrap_or(f64::NAN);
    match name {
        "sin" => jsmath::fd_sin(x),
        "cos" => jsmath::fd_cos(x),
        "tan" => x.tan(),
        "asin" => x.asin(),
        "acos" => x.acos(),
        "atan" => x.atan(),
        "atan2" => libm::atan2(x, y),
        "sqrt" => x.sqrt(),
        "abs" => x.abs(),
        "exp" => x.exp(),
        "ln" => x.ln(),
        "log" => x.log10(),
        "min" => js::min(x, y),
        "max" => js::max(x, y),
        _ => f64::NAN,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tk {
    Num(f64),
    Id(String),
    Sym(char),
    End,
}
#[derive(Clone, Debug)]
struct Token {
    k: Tk,
    at: usize,
}
impl Token {
    fn kind(&self) -> String {
        match &self.k {
            Tk::Num(_) => "num".into(),
            Tk::Id(_) => "id".into(),
            Tk::Sym(c) => c.to_string(),
            Tk::End => "end".into(),
        }
    }
}

fn tokens(s: &str) -> Result<Vec<Token>, Fail> {
    let cs: Vec<char> = s.chars().collect();
    // JS offsets count UTF-16 units
    let mut at16 = Vec::with_capacity(cs.len() + 1);
    let mut acc = 0usize;
    for ch in &cs {
        at16.push(acc);
        acc += ch.len_utf16();
    }
    at16.push(acc);
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let ch = cs[i];
        if js::is_ws(ch) {
            i += 1;
            continue;
        }
        // number: (\d+\.?\d*|\.\d+)([eE][+-]?\d+)?
        let dig = |j: usize| cs.get(j).is_some_and(|c| c.is_ascii_digit());
        let mut j = i;
        let mut is_num = false;
        if dig(j) {
            while dig(j) {
                j += 1;
            }
            if cs.get(j) == Some(&'.') {
                j += 1;
                while dig(j) {
                    j += 1;
                }
            }
            is_num = true;
        } else if cs.get(j) == Some(&'.') && dig(j + 1) {
            j += 1;
            while dig(j) {
                j += 1;
            }
            is_num = true;
        }
        if is_num {
            if matches!(cs.get(j), Some('e') | Some('E')) {
                let mut k = j + 1;
                if matches!(cs.get(k), Some('+') | Some('-')) {
                    k += 1;
                }
                if dig(k) {
                    while dig(k) {
                        k += 1;
                    }
                    j = k;
                }
            }
            let text: String = cs[i..j].iter().collect();
            out.push(Token { k: Tk::Num(js::str_num(&text)), at: at16[i] });
            i = j;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let mut j = i;
            while cs.get(j).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
                j += 1;
            }
            out.push(Token { k: Tk::Id(cs[i..j].iter().collect()), at: at16[i] });
            i = j;
            continue;
        }
        if "+-*/^(),".contains(ch) {
            out.push(Token { k: Tk::Sym(ch), at: at16[i] });
            i += 1;
            continue;
        }
        return Err(fail_at("nurbs.err.formula_char", at16[i], &ch.to_string()));
    }
    out.push(Token { k: Tk::End, at: acc });
    Ok(out)
}

#[derive(Clone, Debug)]
enum Node {
    Num(f64),
    T,
    Neg(Box<Node>),
    Bin(char, Box<Node>, Box<Node>),
    Fn(&'static str, Vec<Node>),
}

/// A compiled formula: `eval(t)` and the names it uses.
#[derive(Clone, Debug)]
pub struct Compiled {
    tree: Node,
    pub uses: Vec<String>,
}

impl Compiled {
    /// `eval(t)`.
    pub fn eval(&self, t: f64) -> f64 {
        ev(&self.tree, t)
    }
}

fn ev(n: &Node, t: f64) -> f64 {
    match n {
        Node::Num(x) => *x,
        Node::T => t,
        Node::Neg(a) => -ev(a, t),
        Node::Bin(op, a, b) => {
            let (x, y) = (ev(a, t), ev(b, t));
            match op {
                '+' => x + y,
                '-' => x - y,
                '*' => x * y,
                '/' => x / y,
                _ => js_pow(x, y),
            }
        }
        Node::Fn(name, args) => {
            let vals: Vec<f64> = args.iter().map(|a| ev(a, t)).collect();
            func(name, &vals)
        }
    }
}

struct Parser<'a> {
    tk: Vec<Token>,
    p: usize,
    depth: usize,
    uses: Vec<String>,
    names: &'a [(String, f64)],
}

impl Parser<'_> {
    fn peek(&self) -> &Token {
        &self.tk[self.p.min(self.tk.len() - 1)]
    }
    fn peek_sym(&self, c: char) -> bool {
        self.peek().k == Tk::Sym(c)
    }
    fn eat(&mut self, c: char) -> Result<(), Fail> {
        let t = self.peek().clone();
        if t.k != Tk::Sym(c) {
            return Err(fail_at("nurbs.err.formula_syntax", t.at, &c.to_string()));
        }
        self.p += 1;
        Ok(())
    }
    fn deeper(&mut self) -> Result<(), Fail> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Fail::with("nurbs.err.formula_deep", vec![("max", FailVar::Num(MAX_DEPTH as f64))]));
        }
        Ok(())
    }
    fn sum(&mut self) -> Result<Node, Fail> {
        let mut a = self.prod()?;
        while self.peek_sym('+') || self.peek_sym('-') {
            let op = if self.peek_sym('+') { '+' } else { '-' };
            self.p += 1;
            let b = self.prod()?;
            a = Node::Bin(op, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn prod(&mut self) -> Result<Node, Fail> {
        let mut a = self.unary()?;
        while self.peek_sym('*') || self.peek_sym('/') {
            let op = if self.peek_sym('*') { '*' } else { '/' };
            self.p += 1;
            let b = self.unary()?;
            a = Node::Bin(op, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn unary(&mut self) -> Result<Node, Fail> {
        if self.peek_sym('-') {
            self.p += 1;
            self.deeper()?;
            let a = self.unary()?;
            self.depth -= 1;
            return Ok(Node::Neg(Box::new(a)));
        }
        if self.peek_sym('+') {
            self.p += 1;
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> Result<Node, Fail> {
        let a = self.atom()?;
        if self.peek_sym('^') {
            self.p += 1;
            self.deeper()?;
            let b = self.unary()?;
            self.depth -= 1;
            return Ok(Node::Bin('^', Box::new(a), Box::new(b)));
        }
        Ok(a)
    }
    fn atom(&mut self) -> Result<Node, Fail> {
        let x = self.peek().clone();
        match &x.k {
            Tk::Num(v) => {
                self.p += 1;
                Ok(Node::Num(*v))
            }
            Tk::Sym('(') => {
                self.p += 1;
                self.deeper()?;
                let a = self.sum()?;
                self.depth -= 1;
                self.eat(')')?;
                Ok(a)
            }
            Tk::Id(name) => {
                self.p += 1;
                if self.peek_sym('(') {
                    let Some(&(fname, nargs)) = FUNCS.iter().find(|(n, _)| n == name) else {
                        return Err(fail_at("nurbs.err.formula_func", x.at, name));
                    };
                    self.p += 1;
                    self.deeper()?;
                    let mut args = vec![self.sum()?];
                    while self.peek_sym(',') {
                        self.p += 1;
                        args.push(self.sum()?);
                    }
                    self.depth -= 1;
                    self.eat(')')?;
                    if args.len() != nargs {
                        return Err(Fail::with(
                            "nurbs.err.formula_args",
                            vec![
                                ("at", FailVar::Num(x.at as f64)),
                                ("text", FailVar::Text(name.clone())),
                                ("n", FailVar::Num(nargs as f64)),
                            ],
                        ));
                    }
                    return Ok(Node::Fn(fname, args));
                }
                if name == "t" {
                    return Ok(Node::T);
                }
                let named = self.names.iter().find(|(n, _)| n == name);
                if let Some((_, val)) = CONSTS.iter().find(|(n, _)| n == name)
                    && named.is_none()
                {
                    return Ok(Node::Num(*val));
                }
                if let Some((_, val)) = named {
                    if !self.uses.contains(name) {
                        self.uses.push(name.clone());
                    }
                    return Ok(Node::Num(*val));
                }
                Err(fail_at("nurbs.err.formula_name", x.at, name))
            }
            _ => Err(fail_at("nurbs.err.formula_syntax", x.at, &if x.k == Tk::End { String::new() } else { x.kind() })),
        }
    }
}

/// `compile(text, names)`: refuses with `nurbs.err.formula_*` and `{ at, text }`.
pub fn compile(text: &str, names: &[(String, f64)]) -> Result<Compiled, Fail> {
    if js::trim(text).is_empty() {
        return Err(Fail::new("nurbs.err.formula_empty"));
    }
    if text.encode_utf16().count() > MAX_LEN {
        return Err(Fail::with("nurbs.err.formula_long", vec![("max", FailVar::Num(MAX_LEN as f64))]));
    }
    let tk = tokens(text)?;
    let mut ps = Parser { tk, p: 0, depth: 0, uses: Vec::new(), names };
    let tree = ps.sum()?;
    if ps.peek().k != Tk::End {
        let t = ps.peek().clone();
        return Err(fail_at("nurbs.err.formula_syntax", t.at, &t.kind()));
    }
    Ok(Compiled { tree, uses: ps.uses })
}

fn is_name(k: &str) -> bool {
    let mut it = k.chars();
    match it.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    it.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
fn reserved(k: &str) -> bool {
    k == "t" || CONSTS.iter().any(|(n, _)| *n == k) || FUNCS.iter().any(|(n, _)| *n == k)
}
fn names_fail(text: &str) -> Fail {
    Fail::with("nurbs.err.formula_names", vec![("text", FailVar::Text(text.to_string()))])
}
fn check_name(out: &[(String, f64)], k: &str) -> Result<(), Fail> {
    if !is_name(k) || reserved(k) {
        return Err(names_fail(k));
    }
    if out.len() >= MAX_NAMES && !out.iter().any(|(n, _)| n == k) {
        return Err(names_fail(k));
    }
    Ok(())
}
fn fin(x: f64, k: &str) -> Result<f64, Fail> {
    if x.is_finite() { Ok(x) } else { Err(names_fail(k)) }
}
fn set(out: &mut Vec<(String, f64)>, k: &str, x: f64) {
    if let Some(e) = out.iter_mut().find(|(n, _)| n == k) {
        e.1 = x;
    } else {
        out.push((k.to_string(), x));
    }
}

/// `parseNames('r = 30; k = 2')`: the names and their numbers, in the order written (also separated by new lines).
pub fn parse_names(text: &str) -> Result<Vec<(String, f64)>, Fail> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for part in text.split([';', '\n']) {
        let s = js::trim(part);
        if s.is_empty() {
            continue;
        }
        // /^([^=]+)=(.+)$/ : a name part, the first '=', then a rest without a line terminator
        let eq = s.find('=');
        let ok = match eq {
            Some(i) if i > 0 => {
                let rest = &s[i + 1..];
                !rest.is_empty() && !rest.contains(['\r', '\u{2028}', '\u{2029}'])
            }
            _ => false,
        };
        if !ok {
            return Err(names_fail(s));
        }
        let i = eq.unwrap_or(0);
        let k = js::trim(&s[..i]);
        check_name(&out, k)?;
        let val = compile(&s[i + 1..], &out)?.eval(0.0);
        let val = fin(val, k)?;
        set(&mut out, k, val);
    }
    Ok(out)
}

/// `parseNames(object)`: the names of a JSON object with their numbers (`Number(value)` of each).
pub fn parse_names_object(obj: &serde_json::Map<String, Value>) -> Result<Vec<(String, f64)>, Fail> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for (k, x) in obj {
        check_name(&out, k)?;
        let n = match x {
            Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
            Value::String(s) => js::str_num(s),
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::Null => 0.0,
            _ => f64::NAN,
        };
        let n = fin(n, k)?;
        set(&mut out, k, n);
    }
    Ok(out)
}

/// What a curve item keeps so it can be opened and rebuilt: `{ x, y, z, t0, t1, names, tol }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub x: String,
    pub y: String,
    pub z: String,
    pub t0: String,
    pub t1: String,
    pub names: String,
    pub tol: f64,
}

/// `cleanFormula(f)`: the record a curve item keeps, or `None` when it is not one.
pub fn clean_formula(x: &Value) -> Option<Formula> {
    let o = x.as_object()?;
    let s = |k: &str| o.get(k).and_then(|v| v.as_str()).map(|t| js::slice16(t, MAX_LEN));
    let (fx, fy, fz, t0, t1) = (s("x")?, s("y")?, s("z")?, s("t0")?, s("t1")?);
    let names = o.get("names").and_then(|v| v.as_str()).map(|t| js::slice16(t, 2000)).unwrap_or_default();
    let tol = match o.get("tol").and_then(|v| v.as_f64()) {
        Some(t) if t.is_finite() && (1e-6..=1000.0).contains(&t) => t,
        _ => 0.01,
    };
    Some(Formula { x: fx, y: fy, z: fz, t0, t1, names, tol })
}

/// The report of a fitted formula curve.
#[derive(Clone, Debug)]
pub struct FormulaReport {
    pub points: usize,
    pub cvs: usize,
    pub error: f64,
    pub tol: f64,
    pub t0: f64,
    pub t1: f64,
    pub closed: bool,
}

fn code(e: &'static str) -> Fail {
    Fail::new(e)
}

/// `curveFromFormulas(f, { maxCvs })`: the curve fitted to the formula and its report. Refuses with a code that names `t`
/// (`formula_nonfinite`, `formula_jump`), `formula_range`, `formula_tol_range`, or `formula_fit` when the fit stayed over the tolerance.
pub fn curve_from_formulas(fm: &Formula, max_cvs: usize) -> Result<(Curve, FormulaReport), Fail> {
    let names = parse_names(&fm.names)?;
    let tol = if fm.tol.is_finite() { fm.tol } else { 0.01 };
    if !(1e-6..=1000.0).contains(&tol) {
        return Err(Fail::new("nurbs.err.formula_tol_range"));
    }
    let cx = compile(&fm.x, &names)?;
    let cy = compile(&fm.y, &names)?;
    let cz = compile(&fm.z, &names)?;
    let t0 = compile(&fm.t0, &names)?.eval(0.0);
    let t1 = compile(&fm.t1, &names)?.eval(0.0);
    if !t0.is_finite() || !t1.is_finite() || !(t1 > t0) {
        return Err(Fail::with("nurbs.err.formula_range", vec![("t0", FailVar::Num(t0)), ("t1", FailVar::Num(t1))]));
    }
    let at = |t: f64| -> [f64; 3] { [cx.eval(t), cy.eval(t), cz.eval(t)] };
    let mut pts: Vec<[f64; 3]> = Vec::with_capacity(SAMPLES);
    for i in 0..SAMPLES {
        let t = if i == SAMPLES - 1 { t1 } else { t0 + (t1 - t0) * i as f64 / (SAMPLES - 1) as f64 };
        let q = at(t);
        if !q.iter().all(|x| x.is_finite()) || q.iter().any(|x| x.abs() > 1e9) {
            return Err(Fail::with("nurbs.err.formula_nonfinite", vec![("t", FailVar::Num(t))]));
        }
        pts.push(q);
    }
    let steps: Vec<f64> = (1..pts.len()).map(|i| v::dist(&pts[i], &pts[i - 1])).collect();
    let mut sorted = steps.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let med = sorted[steps.len() >> 1];
    let mut size = 0.0;
    for q in &pts {
        for r in [pts[0], pts[pts.len() >> 1], pts[pts.len() - 1]] {
            size = js::max(size, v::dist(q, &r));
        }
    }
    for (i, d) in steps.iter().enumerate() {
        if *d > 0.5 * size && *d > 8.0 * js::max(med, 1e-12) {
            return Err(Fail::with(
                "nurbs.err.formula_jump",
                vec![("t", FailVar::Num(t0 + (t1 - t0) * (i as f64 + 0.5) / (SAMPLES - 1) as f64))],
            ));
        }
    }
    let g = |s: f64| at(t0 + (t1 - t0) * s);
    let (mut curve, deviation) = f::fit_to(&g, 3, tol, max_cvs, 8, None).map_err(code)?;
    let mut err = 0.0;
    for (i, p) in pts.iter().enumerate() {
        err = js::max(err, v::dist(&c::point(&curve, i as f64 / (SAMPLES - 1) as f64), p));
    }
    err = js::max(err, deviation);
    if err > tol {
        return Err(Fail::with("nurbs.err.formula_fit", vec![("error", FailVar::Num(err)), ("tol", FailVar::Num(tol))]));
    }
    let n = curve.cvs.len();
    let eps = js::max(1e-6, size * 1e-9);
    let closed = v::dist(&curve.cvs[0], &curve.cvs[n - 1]) <= eps || v::dist(&pts[0], &pts[pts.len() - 1]) <= eps;
    if closed {
        curve.cvs[n - 1] = curve.cvs[0];
    }
    Ok((curve, FormulaReport { points: pts.len(), cvs: n, error: err, tol, t0, t1, closed }))
}
