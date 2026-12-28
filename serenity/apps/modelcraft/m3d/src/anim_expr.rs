//! The driver expressions of `render/anim.js` (0.7 AN.4): `compileExpr`, its function and constant tables (`FUNCS`,
//! `CONSTS`), the operator precedences, and the variable-name test (`VAR_RE`). Ported from
//! `modelcraft-0.17.0/app/render/anim.js` (shipped unchanged by ModelCraft, BimCraft, CivilCraft and PartCraft).
//!
//! `compile_expr(src)` checks an expression and turns it into steps (no eval): numbers, names (variables, pi, e),
//! `+ - * / % ^` (power, right to left; `**` is `^`), unary minus, `( )`, functions with fixed argument counts. A result
//! that is not a finite number runs as 0.
//!
//! Faithful to the JavaScript, defects included (see the tests): `2^-3` runs as `-3` (the unary minus pops the power before
//! it), `sin()` is accepted and runs as 0 (an empty argument list counts as one argument over an empty stack: the typed
//! array the JS uses reads `undefined` below its start and ignores writes there), and the names `constructor` and
//! `__proto__` are looked up on the JS tables as properties of `Object.prototype` (so they read as a NaN constant, and as a
//! function they fail with `args`). Positions (`at`) are UTF-16 offsets, as in JS.

use crate::js;
use crate::jsmath::JsMath;
use std::collections::HashMap;

/// `LIMITS.expr`
pub const EXPR_LIMIT: usize = 400;

/// A function of `FUNCS`: its argument count and its body.
type Func = (usize, fn(&[f64]) -> f64);

fn arg(a: &[f64], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}
fn clamp3(x: f64, lo: f64, hi: f64) -> f64 {
    js::min(js::max(x, lo), hi)
}

/// `FUNCS[name]` (name in lower case).
pub fn func(name: &str) -> Option<Func> {
    fn f_sin(a: &[f64]) -> f64 {
        arg(a, 0).jsin()
    }
    fn f_cos(a: &[f64]) -> f64 {
        arg(a, 0).jcos()
    }
    fn f_tan(a: &[f64]) -> f64 {
        arg(a, 0).jtan()
    }
    fn f_asin(a: &[f64]) -> f64 {
        arg(a, 0).jasin()
    }
    fn f_acos(a: &[f64]) -> f64 {
        arg(a, 0).jacos()
    }
    fn f_atan(a: &[f64]) -> f64 {
        arg(a, 0).jatan()
    }
    fn f_atan2(a: &[f64]) -> f64 {
        arg(a, 0).jatan2(arg(a, 1))
    }
    fn f_abs(a: &[f64]) -> f64 {
        arg(a, 0).abs()
    }
    fn f_sqrt(a: &[f64]) -> f64 {
        arg(a, 0).sqrt()
    }
    fn f_exp(a: &[f64]) -> f64 {
        libm::exp(arg(a, 0))
    }
    fn f_log(a: &[f64]) -> f64 {
        libm::log(arg(a, 0))
    }
    fn f_floor(a: &[f64]) -> f64 {
        arg(a, 0).floor()
    }
    fn f_ceil(a: &[f64]) -> f64 {
        arg(a, 0).ceil()
    }
    fn f_round(a: &[f64]) -> f64 {
        js::round(arg(a, 0))
    }
    fn f_sign(a: &[f64]) -> f64 {
        js::sign(arg(a, 0))
    }
    fn f_pow(a: &[f64]) -> f64 {
        arg(a, 0).jpow(arg(a, 1))
    }
    fn f_min(a: &[f64]) -> f64 {
        js::min(arg(a, 0), arg(a, 1))
    }
    fn f_max(a: &[f64]) -> f64 {
        js::max(arg(a, 0), arg(a, 1))
    }
    fn f_clamp(a: &[f64]) -> f64 {
        clamp3(arg(a, 0), arg(a, 1), arg(a, 2))
    }
    fn f_lerp(a: &[f64]) -> f64 {
        arg(a, 0) + (arg(a, 1) - arg(a, 0)) * arg(a, 2)
    }
    fn f_rad(a: &[f64]) -> f64 {
        (arg(a, 0) * std::f64::consts::PI) / 180.0
    }
    fn f_deg(a: &[f64]) -> f64 {
        (arg(a, 0) * 180.0) / std::f64::consts::PI
    }
    fn f_smoothstep(a: &[f64]) -> f64 {
        let (lo, hi, x) = (arg(a, 0), arg(a, 1), arg(a, 2));
        let d = hi - lo;
        let d = if d == 0.0 || d.is_nan() { 1e-12 } else { d };
        let k = clamp3((x - lo) / d, 0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    }
    Some(match name {
        "sin" => (1, f_sin),
        "cos" => (1, f_cos),
        "tan" => (1, f_tan),
        "asin" => (1, f_asin),
        "acos" => (1, f_acos),
        "atan" => (1, f_atan),
        "atan2" => (2, f_atan2),
        "abs" => (1, f_abs),
        "sqrt" => (1, f_sqrt),
        "exp" => (1, f_exp),
        "log" => (1, f_log),
        "floor" => (1, f_floor),
        "ceil" => (1, f_ceil),
        "round" => (1, f_round),
        "sign" => (1, f_sign),
        "pow" => (2, f_pow),
        "min" => (2, f_min),
        "max" => (2, f_max),
        "clamp" => (3, f_clamp),
        "lerp" => (3, f_lerp),
        "rad" => (1, f_rad),
        "deg" => (1, f_deg),
        "smoothstep" => (3, f_smoothstep),
        _ => return None,
    })
}

/// `CONSTS[name]` (name in lower case): pi and e.
pub fn constant(name: &str) -> Option<f64> {
    match name {
        "pi" => Some(std::f64::consts::PI),
        "e" => Some(std::f64::consts::E),
        _ => None,
    }
}

/// The names the JS tables answer for because they are properties of every object: `FUNCS['constructor']` is `Object`,
/// `CONSTS['__proto__']` is `Object.prototype`.
fn is_object_property(lower: &str) -> bool {
    lower == "constructor" || lower == "__proto__"
}

/// `FUNCS[lower]` as a truthy test (as `cleanDriver` and `compileExpr` use it).
pub fn is_func_name(lower: &str) -> bool {
    func(lower).is_some() || is_object_property(lower)
}
/// `CONSTS[lower] !== undefined`.
pub fn is_const_name(lower: &str) -> bool {
    constant(lower).is_some() || is_object_property(lower)
}

/// `VAR_RE = /^[a-z_][a-z0-9_]{0,15}$/i`
pub fn var_name_ok(s: &str) -> bool {
    let n = s.chars().count();
    if n == 0 || n > 16 {
        return false;
    }
    let mut it = s.chars();
    match it.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    it.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `PREC[op]`
fn prec(op: &str) -> u8 {
    match op {
        "+" | "-" => 1,
        "*" | "/" | "%" => 2,
        "^" => 4,
        "neg" => 3,
        _ => 0,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Num(f64),
    Var(String),
    Fn(String),
    Op(String),
}

#[derive(Clone, Debug)]
enum Tk {
    Num(f64),
    Name(String),
    Op(String),
}

#[derive(Clone, Debug)]
enum Opn {
    Fn { name: String, at: usize },
    Open { is_fn: bool },
    Op(String),
}

/// What `compileExpr` returns: `ok` with the variable names and the steps, or an error code (`empty`, `long`, `char`,
/// `syntax`, `func`, `name`, `paren`, `args`) and its position.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub ok: bool,
    pub error: Option<&'static str>,
    pub at: usize,
    /// the variables, in the order first met
    pub names: Vec<String>,
    steps: Vec<Step>,
}

fn bad(error: &'static str, at: usize) -> Expr {
    Expr { ok: false, error: Some(error), at, names: Vec::new(), steps: Vec::new() }
}

fn is_digit(c: u16) -> bool {
    (0x30..=0x39).contains(&c)
}
fn is_alpha_(c: u16) -> bool {
    (0x41..=0x5A).contains(&c) || (0x61..=0x7A).contains(&c) || c == 0x5F
}
fn is_ws16(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(js::is_ws)
}
fn str16(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}

/// the exponent `e[+-]?\d+` at `i` (case-insensitive), its end, or None
fn exponent(u: &[u16], i: usize) -> Option<usize> {
    if !matches!(u.get(i), Some(0x65) | Some(0x45)) {
        return None;
    }
    let mut j = i + 1;
    if matches!(u.get(j), Some(0x2B) | Some(0x2D)) {
        j += 1;
    }
    let d = j;
    while u.get(j).is_some_and(|&c| is_digit(c)) {
        j += 1;
    }
    if j > d { Some(j) } else { None }
}

/// one token at `i` as the sticky regex reads it → (token, end)
fn token_at(u: &[u16], i: usize) -> Option<(Tk, usize)> {
    let c = *u.get(i)?;
    if is_digit(c) {
        let mut j = i;
        while u.get(j).is_some_and(|&c| is_digit(c)) {
            j += 1;
        }
        if u.get(j) == Some(&0x2E) {
            j += 1;
        }
        while u.get(j).is_some_and(|&c| is_digit(c)) {
            j += 1;
        }
        if let Some(e) = exponent(u, j) {
            j = e;
        }
        return Some((Tk::Num(js::str_num(&str16(u.get(i..j)?))), j));
    }
    if c == 0x2E && u.get(i + 1).is_some_and(|&c| is_digit(c)) {
        let mut j = i + 1;
        while u.get(j).is_some_and(|&c| is_digit(c)) {
            j += 1;
        }
        if let Some(e) = exponent(u, j) {
            j = e;
        }
        return Some((Tk::Num(js::str_num(&str16(u.get(i..j)?))), j));
    }
    if is_alpha_(c) {
        let mut j = i + 1;
        while u.get(j).is_some_and(|&c| is_alpha_(c) || is_digit(c)) {
            j += 1;
        }
        return Some((Tk::Name(str16(u.get(i..j)?)), j));
    }
    if c == 0x2A && u.get(i + 1) == Some(&0x2A) {
        return Some((Tk::Op("^".to_string()), i + 2));
    }
    if matches!(c, 0x2D | 0x2B | 0x2A | 0x2F | 0x25 | 0x5E | 0x28 | 0x29 | 0x2C) {
        return Some((Tk::Op(str16(&[c])), i + 1));
    }
    None
}

/// `compileExpr(src)`
pub fn compile_expr(src: &str) -> Expr {
    if js::trim(src).is_empty() {
        return bad("empty", 0);
    }
    let u: Vec<u16> = src.encode_utf16().collect();
    if u.len() > EXPR_LIMIT {
        return bad("long", 0);
    }
    let mut toks: Vec<(Tk, usize)> = Vec::new();
    let mut i = 0;
    while i < u.len() {
        if u.get(i).is_some_and(|&c| is_ws16(c)) {
            i += 1;
            continue;
        }
        match token_at(&u, i) {
            None => return bad("char", i),
            Some((t, end)) => {
                toks.push((t, i));
                i = end;
            }
        }
    }
    // shunting-yard → steps
    let mut out: Vec<Step> = Vec::new();
    let mut ops: Vec<Opn> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut expect_value = true;
    let mut argc: Vec<i64> = Vec::new();
    let is_open = |t: Option<&(Tk, usize)>| matches!(t, Some((Tk::Op(o), _)) if o == "(");
    for j in 0..toks.len() {
        let Some((tk, at)) = toks.get(j) else { break };
        let at = *at;
        match tk {
            Tk::Num(v) => {
                if !expect_value {
                    return bad("syntax", at);
                }
                out.push(Step::Num(*v));
                expect_value = false;
                continue;
            }
            Tk::Name(name) => {
                if !expect_value {
                    return bad("syntax", at);
                }
                let lw = name.to_lowercase();
                if is_open(toks.get(j + 1)) {
                    if !is_func_name(&lw) {
                        return bad("func", at);
                    }
                    ops.push(Opn::Fn { name: lw, at });
                    continue;
                }
                if let Some(c) = constant(&lw) {
                    out.push(Step::Num(c));
                } else if is_object_property(&lw) {
                    // CONSTS['constructor'] is a function: stored as a step value, it reads as NaN
                    out.push(Step::Num(f64::NAN));
                } else {
                    if !var_name_ok(name) {
                        return bad("name", at);
                    }
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                    out.push(Step::Var(name.clone()));
                }
                expect_value = false;
                continue;
            }
            Tk::Op(v) => {
                let v = v.as_str();
                if v == "(" {
                    if !expect_value {
                        return bad("syntax", at);
                    }
                    let is_fn = matches!(ops.last(), Some(Opn::Fn { .. }));
                    ops.push(Opn::Open { is_fn });
                    argc.push(1);
                    continue;
                }
                if v == "," {
                    if expect_value {
                        return bad("syntax", at);
                    }
                    while !matches!(ops.last(), None | Some(Opn::Open { .. })) {
                        if let Some(o) = ops.pop() {
                            push_out(&mut out, o);
                        }
                    }
                    if !matches!(ops.last(), Some(Opn::Open { is_fn: true })) {
                        return bad("syntax", at);
                    }
                    if let Some(a) = argc.last_mut() {
                        *a += 1;
                    }
                    expect_value = true;
                    continue;
                }
                if v == ")" {
                    if expect_value && !(j > 0 && is_open(toks.get(j - 1))) {
                        return bad("syntax", at);
                    }
                    while !matches!(ops.last(), None | Some(Opn::Open { .. })) {
                        if let Some(o) = ops.pop() {
                            push_out(&mut out, o);
                        }
                    }
                    if ops.is_empty() {
                        return bad("paren", at);
                    }
                    let open = ops.pop();
                    let n = argc.pop().unwrap_or(0);
                    if matches!(open, Some(Opn::Open { is_fn: true })) {
                        match ops.pop() {
                            Some(Opn::Fn { name, at: fat }) => {
                                let arity = func(&name).map(|f| f.0 as i64);
                                if arity != Some(n) {
                                    return bad("args", fat);
                                }
                                out.push(Step::Fn(name));
                            }
                            _ => return bad("args", 0),
                        }
                    } else if expect_value {
                        return bad("syntax", at);
                    }
                    expect_value = false;
                    continue;
                }
                // an operator
                let mut op = v.to_string();
                if expect_value {
                    if v == "-" {
                        op = "neg".to_string();
                    } else if v == "+" {
                        continue;
                    } else {
                        return bad("syntax", at);
                    }
                }
                while let Some(Opn::Op(top)) = ops.last() {
                    let right = op == "^" || op == "neg";
                    if prec(top) > prec(&op) || (prec(top) == prec(&op) && !right) {
                        if let Some(o) = ops.pop() {
                            push_out(&mut out, o);
                        }
                    } else {
                        break;
                    }
                }
                ops.push(Opn::Op(op));
                expect_value = true;
            }
        }
    }
    let end = src.encode_utf16().count();
    if expect_value {
        return bad("syntax", end);
    }
    while let Some(o) = ops.pop() {
        if matches!(o, Opn::Open { .. } | Opn::Fn { .. }) {
            return bad("paren", end);
        }
        push_out(&mut out, o);
    }
    if out.len() > 1000 {
        return bad("long", 0);
    }
    Expr { ok: true, error: None, at: 0, names, steps: out }
}

fn push_out(out: &mut Vec<Step>, o: Opn) {
    match o {
        Opn::Op(v) => out.push(Step::Op(v)),
        Opn::Fn { name, .. } => out.push(Step::Fn(name)),
        Opn::Open { .. } => {}
    }
}

impl Expr {
    /// `run(vars)`: the value (a result that is not a finite number is 0). A variable that is missing or not a finite
    /// number reads as 0. Not ok: 0.
    pub fn run(&self, vars: &HashMap<String, f64>) -> f64 {
        // the JS's Float64Array: reads below 0 or past the end are undefined (NaN in arithmetic), writes there are lost
        let mut st = vec![0.0f64; self.steps.len() + 1];
        let mut n: isize = 0;
        fn rd(st: &[f64], i: isize) -> f64 {
            usize::try_from(i).ok().and_then(|k| st.get(k).copied()).unwrap_or(f64::NAN)
        }
        fn wr(st: &mut [f64], i: isize, v: f64) {
            if let Some(slot) = usize::try_from(i).ok().and_then(|k| st.get_mut(k)) {
                *slot = v;
            }
        }
        for s in &self.steps {
            match s {
                Step::Num(v) => {
                    wr(&mut st, n, *v);
                    n += 1;
                }
                Step::Var(name) => {
                    let x = vars.get(name).copied().filter(|x| x.is_finite()).unwrap_or(0.0);
                    wr(&mut st, n, x);
                    n += 1;
                }
                Step::Fn(name) => {
                    let (c, f) = match func(name) {
                        Some(x) => x,
                        None => (0, (|_: &[f64]| f64::NAN) as fn(&[f64]) -> f64),
                    };
                    n -= c as isize;
                    let args: Vec<f64> = (0..c as isize).map(|q| rd(&st, n + q)).collect();
                    wr(&mut st, n, f(&args));
                    n += 1;
                }
                Step::Op(o) if o == "neg" => {
                    let v = -rd(&st, n - 1);
                    wr(&mut st, n - 1, v);
                }
                Step::Op(o) => {
                    n -= 1;
                    let b = rd(&st, n);
                    let a = rd(&st, n - 1);
                    let r = match o.as_str() {
                        "+" => a + b,
                        "-" => a - b,
                        "*" => a * b,
                        "/" => a / b,
                        "%" => a % b,
                        _ => a.jpow(b),
                    };
                    wr(&mut st, n - 1, r);
                }
            }
        }
        let r = rd(&st, 0);
        if r.is_finite() { r } else { 0.0 }
    }
}
