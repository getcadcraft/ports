//! soft/formula.js — a soft shape typed as a formula in x, y, z. No DOM. Our own small reader: the text is read into a tree; nothing a person typed (or a
//! file carries) is ever run as program text, and it can reach only its own x, y, z and parameters. It is total: no loops or assignments, and length,
//! depth and size are bounded.
//!
//! numbers · x y z · pi · named parameters · + - * / ^ · brackets; sin cos tan abs sqrt exp log floor (1) · min max (2 or more) · mod pow (2) ·
//! clamp mix smoothstep (3) · length(x, y, z) · noise(x, y, z) (-1 to 1, the noise the Displace modifier uses).
//!
//! `read_formula(text)` → `Ok(Formula { names })` (then `make(values)` gives the function) or `Err(FormulaError { code, pos, name })`: pos is the character
//! (from 1, counted as JavaScript counts: UTF-16 units) where it went wrong; codes: empty long deep big char number end expected unknown args names.
//! `starter(id, s)` is the ready formulas; `STARTERS` their ids.

use crate::jsmath::JsMath;
use crate::mesh_modifiers::noise3;

pub const LIMIT_LENGTH: usize = 1000;
pub const LIMIT_DEPTH: usize = 40;
pub const LIMIT_NODES: usize = 400;
pub const LIMIT_NAMES: usize = 12;
const HUGE: f64 = 1e30;

const F1: [&str; 8] = ["sin", "cos", "tan", "abs", "sqrt", "exp", "log", "floor"];
const F2: [&str; 2] = ["mod", "pow"];
const F3: [&str; 5] = ["clamp", "mix", "smoothstep", "length", "noise"];
const MANY: [&str; 2] = ["min", "max"];

/// `isReserved(n)`.
pub fn is_reserved(n: &str) -> bool {
    n == "x" || n == "y" || n == "z" || n == "pi" || F1.contains(&n) || F2.contains(&n) || F3.contains(&n) || MANY.contains(&n)
}
/// `NAME_RE`: `^[A-Za-z_][A-Za-z0-9_]{0,23}$`.
pub fn is_name(n: &str) -> bool {
    let b = n.as_bytes();
    !b.is_empty()
        && b.len() <= 24
        && (b[0].is_ascii_alphabetic() || b[0] == b'_')
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// `{ code, pos, name }`
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaError {
    pub code: &'static str,
    pub pos: usize,
    pub name: String,
}
fn bad(code: &'static str, pos: usize, name: &str) -> FormulaError {
    FormulaError { code, pos, name: name.to_string() }
}

enum Node {
    Num(f64),
    X,
    Y,
    Z,
    Par(usize),
    Neg(Box<Node>),
    Bin(u8, Box<Node>, Box<Node>),
    Pow(Box<Node>, Box<Node>),
    Call1(&'static str, Box<Node>),
    Call2(&'static str, Box<Node>, Box<Node>),
    Call3(&'static str, Box<Node>, Box<Node>, Box<Node>),
    Many(&'static str, Box<Node>, Box<Node>),
}

fn clamp(v: f64, a: f64, b: f64) -> f64 {
    crate::js::min(crate::js::max(v, a), b)
}

impl Node {
    fn eval(&self, x: f64, y: f64, z: f64, p: &[f64]) -> f64 {
        match self {
            Node::Num(v) => *v,
            Node::X => x,
            Node::Y => y,
            Node::Z => z,
            Node::Par(i) => p.get(*i).copied().unwrap_or(f64::NAN),
            Node::Neg(a) => -a.eval(x, y, z, p),
            Node::Bin(op, l, r) => {
                let (a, b) = (l.eval(x, y, z, p), r.eval(x, y, z, p));
                match op {
                    b'+' => a + b,
                    b'-' => a - b,
                    b'*' => a * b,
                    _ => a / b,
                }
            }
            Node::Pow(a, b) => a.eval(x, y, z, p).jpow(b.eval(x, y, z, p)),
            Node::Call1(f, a) => {
                let v = a.eval(x, y, z, p);
                match *f {
                    "sin" => v.jsin(),
                    "cos" => v.jcos(),
                    "tan" => v.jtan(),
                    "abs" => v.abs(),
                    "sqrt" => v.sqrt(),
                    "exp" => libm::exp(v),
                    "log" => libm::log(v),
                    _ => v.floor(),
                }
            }
            Node::Call2(f, a, b) => {
                let (a, b) = (a.eval(x, y, z, p), b.eval(x, y, z, p));
                if *f == "mod" { if b == 0.0 { 0.0 } else { a - b * (a / b).floor() } } else { a.jpow(b) }
            }
            Node::Call3(f, a, b, c) => {
                let (a, b, c) = (a.eval(x, y, z, p), b.eval(x, y, z, p), c.eval(x, y, z, p));
                match *f {
                    "clamp" => clamp(a, b, c),
                    "mix" => a + (b - a) * c,
                    "smoothstep" => {
                        let d = b - a;
                        let t = clamp((c - a) / if d == 0.0 || d.is_nan() { 1e-30 } else { d }, 0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                    "length" => (a * a + b * b + c * c).sqrt(),
                    _ => {
                        if a.abs() < 1e9 && b.abs() < 1e9 && c.abs() < 1e9 {
                            noise3(a, b, c, 1)
                        } else {
                            0.0
                        }
                    }
                }
            }
            Node::Many(f, a, b) => {
                let (a, b) = (a.eval(x, y, z, p), b.eval(x, y, z, p));
                if *f == "min" { crate::js::min(a, b) } else { crate::js::max(a, b) }
            }
        }
    }
}

/// A formula read: its parameter names, and the tree that `make` turns into a function.
pub struct Formula {
    pub names: Vec<String>,
    tree: Node,
}
impl Formula {
    /// `make(values)` → `f(x, y, z)`: never NaN or endless; what cannot be worked out is empty space.
    pub fn make(&self, values: &[f64]) -> impl Fn(f64, f64, f64) -> f64 + '_ {
        let p: Vec<f64> = (0..self.names.len()).map(|i| values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0)).collect();
        move |x, y, z| {
            let v = self.tree.eval(x, y, z, &p);
            if v > HUGE {
                HUGE
            } else if v < -HUGE {
                -HUGE
            } else if !v.is_nan() {
                v
            } else {
                HUGE
            }
        }
    }
}

struct Reader {
    src: Vec<u16>,
    at: usize,
    nodes: usize,
    depth: usize,
    names: Vec<String>,
}
type R<T> = Result<T, FormulaError>;

fn is_space(c: u16) -> bool {
    matches!(c, 32 | 9 | 13 | 10)
}
fn is_digit(c: u16) -> bool {
    (48..=57).contains(&c)
}
fn is_alpha(c: u16) -> bool {
    (65..=90).contains(&c) || (97..=122).contains(&c) || c == 95
}
fn text(u: &[u16]) -> String {
    String::from_utf16_lossy(u)
}

impl Reader {
    fn space(&mut self) {
        while self.at < self.src.len() && is_space(self.src[self.at]) {
            self.at += 1;
        }
    }
    /// the next character (None at the end)
    fn peek(&mut self) -> Option<u16> {
        self.space();
        self.src.get(self.at).copied()
    }
    fn need(&mut self, ch: u16) -> R<()> {
        if self.peek() != Some(ch) {
            return Err(bad("expected", self.at + 1, &text(&[ch])));
        }
        self.at += 1;
        Ok(())
    }
    fn node(&mut self, n: Node) -> R<Node> {
        self.nodes += 1;
        if self.nodes > LIMIT_NODES {
            return Err(bad("big", self.at + 1, ""));
        }
        Ok(n)
    }
    fn deeper(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > LIMIT_DEPTH {
            return Err(bad("deep", self.at + 1, ""));
        }
        Ok(())
    }
    fn sum(&mut self) -> R<Node> {
        let mut a = self.product()?;
        loop {
            let op = self.peek().unwrap_or(0);
            if op != u16::from(b'+') && op != u16::from(b'-') {
                return Ok(a);
            }
            self.at += 1;
            let r = self.product()?;
            a = self.node(Node::Bin(op as u8, Box::new(a), Box::new(r)))?;
        }
    }
    fn product(&mut self) -> R<Node> {
        let mut a = self.unary()?;
        loop {
            let op = self.peek().unwrap_or(0);
            if op != u16::from(b'*') && op != u16::from(b'/') {
                return Ok(a);
            }
            self.at += 1;
            let r = self.unary()?;
            a = self.node(Node::Bin(op as u8, Box::new(a), Box::new(r)))?;
        }
    }
    fn unary(&mut self) -> R<Node> {
        let op = self.peek().unwrap_or(0);
        if op == u16::from(b'-') || op == u16::from(b'+') {
            self.at += 1;
            self.deeper()?;
            let a = self.unary()?;
            self.depth -= 1;
            return if op == u16::from(b'+') { Ok(a) } else { self.node(Node::Neg(Box::new(a))) };
        }
        self.power()
    }
    fn power(&mut self) -> R<Node> {
        let a = self.atom()?;
        if self.peek() != Some(u16::from(b'^')) {
            return Ok(a);
        }
        self.at += 1;
        self.deeper()?;
        let b = self.unary()?;
        self.depth -= 1;
        self.node(Node::Pow(Box::new(a), Box::new(b)))
    }
    fn atom(&mut self) -> R<Node> {
        let c = self.peek();
        let start = self.at;
        let end = c.is_none();
        let c = c.unwrap_or(0);
        if !end && c == u16::from(b'(') {
            self.at += 1;
            self.deeper()?;
            let a = self.sum()?;
            self.need(u16::from(b')'))?;
            self.depth -= 1;
            return Ok(a);
        }
        if !end && (is_digit(c) || c == u16::from(b'.')) {
            let (len, v) = self.number();
            if !v.is_finite() {
                return Err(bad("number", start + 1, ""));
            }
            self.at += len;
            return self.node(Node::Num(v));
        }
        if !end && is_alpha(c) {
            let mut e = self.at;
            while e < self.src.len() && (is_alpha(self.src[e]) || is_digit(self.src[e])) {
                e += 1;
            }
            let word = text(&self.src[self.at..e]);
            self.at = e;
            match word.as_str() {
                "x" => return self.node(Node::X),
                "y" => return self.node(Node::Y),
                "z" => return self.node(Node::Z),
                "pi" => return self.node(Node::Num(std::f64::consts::PI)),
                _ => {}
            }
            if self.peek() == Some(u16::from(b'(')) {
                return self.call(&word, start);
            }
            if is_reserved(&word) {
                return Err(bad("expected", self.at + 1, "("));
            }
            if !is_name(&word) {
                return Err(bad("unknown", start + 1, &word.chars().take(24).collect::<String>()));
            }
            let i = match self.names.iter().position(|n| *n == word) {
                Some(i) => i,
                None => {
                    if self.names.len() >= LIMIT_NAMES {
                        return Err(bad("names", start + 1, &word));
                    }
                    self.names.push(word);
                    self.names.len() - 1
                }
            };
            return self.node(Node::Par(i));
        }
        Err(bad(if end { "end" } else { "char" }, self.at + 1, &if end { String::new() } else { text(&[c]) }))
    }
    /// `/^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/` at `at`: its length and value (NaN when nothing matches).
    fn number(&self) -> (usize, f64) {
        let s = &self.src[self.at..];
        let digits = |from: usize| s[from..].iter().take_while(|c| is_digit(**c)).count();
        let mut i = digits(0);
        if i > 0 {
            if s.get(i) == Some(&u16::from(b'.')) {
                i += 1;
                i += digits(i);
            }
        } else if s.first() == Some(&u16::from(b'.')) && digits(1) > 0 {
            i = 1 + digits(1);
        } else {
            return (0, f64::NAN);
        }
        if matches!(s.get(i), Some(&c) if c == u16::from(b'e') || c == u16::from(b'E')) {
            let mut j = i + 1;
            if matches!(s.get(j), Some(&c) if c == u16::from(b'+') || c == u16::from(b'-')) {
                j += 1;
            }
            let d = digits(j);
            if d > 0 {
                i = j + d;
            }
        }
        let t: String = s[..i].iter().map(|&c| c as u8 as char).collect();
        let t = if t.starts_with('.') { format!("0{t}") } else { t };
        (i, t.parse::<f64>().unwrap_or(f64::NAN))
    }
    fn call(&mut self, word: &str, start: usize) -> R<Node> {
        let (f1, f2, f3, many) = (F1.contains(&word), F2.contains(&word), F3.contains(&word), MANY.contains(&word));
        if !(f1 || f2 || f3 || many) {
            return Err(bad("unknown", start + 1, &word.chars().take(24).collect::<String>()));
        }
        self.at += 1;
        self.deeper()?;
        let mut args = vec![self.sum()?];
        while self.peek() == Some(u16::from(b',')) {
            self.at += 1;
            if args.len() >= 16 {
                return Err(bad("args", start + 1, word));
            }
            args.push(self.sum()?);
        }
        self.need(u16::from(b')'))?;
        self.depth -= 1;
        let want = if f1 {
            1
        } else if f2 {
            2
        } else if f3 {
            3
        } else {
            0
        };
        if if want != 0 { args.len() != want } else { args.len() < 2 } {
            return Err(bad("args", start + 1, word));
        }
        let name = |list: &[&'static str]| list.iter().copied().find(|n| *n == word).unwrap_or("");
        let mut it = args.into_iter();
        let n = match want {
            1 => Node::Call1(name(&F1), Box::new(it.next().unwrap_or(Node::Num(0.0)))),
            2 => {
                let (a, b) = (it.next().unwrap_or(Node::Num(0.0)), it.next().unwrap_or(Node::Num(0.0)));
                Node::Call2(name(&F2), Box::new(a), Box::new(b))
            }
            3 => {
                let (a, b, c) =
                    (it.next().unwrap_or(Node::Num(0.0)), it.next().unwrap_or(Node::Num(0.0)), it.next().unwrap_or(Node::Num(0.0)));
                Node::Call3(name(&F3), Box::new(a), Box::new(b), Box::new(c))
            }
            _ => {
                let f = name(&MANY);
                let mut acc = it.next().unwrap_or(Node::Num(0.0));
                for r in it {
                    acc = Node::Many(f, Box::new(acc), Box::new(r));
                }
                acc
            }
        };
        self.node(n)
    }
}

/// `readFormula(text)`
pub fn read_formula(text: &str) -> Result<Formula, FormulaError> {
    if crate::js::trim(text).is_empty() {
        return Err(bad("empty", 1, ""));
    }
    let src: Vec<u16> = text.encode_utf16().collect();
    if src.len() > LIMIT_LENGTH {
        return Err(bad("long", LIMIT_LENGTH + 1, ""));
    }
    let mut r = Reader { src, at: 0, nodes: 0, depth: 0, names: Vec::new() };
    let tree = r.sum()?;
    if let Some(c) = r.peek() {
        return Err(bad("char", r.at + 1, &String::from_utf16_lossy(&[c])));
    }
    Ok(Formula { names: r.names, tree })
}

/// `{ name, value, min, max }`
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: &'static str,
    pub value: f64,
    pub min: f64,
    pub max: f64,
}
/// `starter(id, s)`: `{ expr, scale, params }`
#[derive(Clone, Debug, PartialEq)]
pub struct Starter {
    pub expr: &'static str,
    pub scale: f64,
    pub params: Vec<Param>,
}
/// The ids of the ready formulas.
pub const STARTERS: [&str; 7] = ["ball", "waves", "gyroid", "schwarz", "rough", "column", "terraces"];

fn par(name: &'static str, value: f64, min: f64, max: f64) -> Param {
    Param { name, value, min, max }
}
/// `Number(v.toPrecision(3))`
fn round3(v: f64) -> f64 {
    crate::js::to_precision(v, 3).parse::<f64>().unwrap_or_else(|_| match crate::js::to_precision(v, 3).as_str() {
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ => f64::NAN,
    })
}
/// `starter(id, s)`: the ready formula of that id (any other: the ball), every length following the box's half side s.
pub fn starter(id: &str, s: f64) -> Starter {
    let round = round3;
    let pi = std::f64::consts::PI;
    match id {
        "waves" => Starter {
            expr: "z - a * sin(x * k) * cos(y * k)",
            scale: 0.5,
            params: vec![par("a", round(s * 0.2), 0.0, round(s * 0.6)), par("k", round(4.0 / s), round(1.0 / s), round(10.0 / s))],
        },
        "gyroid" => Starter {
            expr: "abs(sin(x*k)*cos(y*k) + sin(y*k)*cos(z*k) + sin(z*k)*cos(x*k)) - t",
            scale: round(s / 6.0),
            params: vec![par("k", round(pi * 1.5 / s), round(1.0 / s), round(8.0 / s)), par("t", 0.5, 0.15, 1.2)],
        },
        "schwarz" => Starter {
            expr: "abs(cos(x*k) + cos(y*k) + cos(z*k)) - t",
            scale: round(s / 6.0),
            params: vec![par("k", round(pi * 1.5 / s), round(1.0 / s), round(8.0 / s)), par("t", 0.6, 0.2, 1.5)],
        },
        "rough" => Starter {
            expr: "length(x, y, z) - r + a * noise(x * k, y * k, z * k)",
            scale: 0.6,
            params: vec![
                par("r", round(s * 0.7), 0.0, round(s)),
                par("a", round(s * 0.15), 0.0, round(s * 0.4)),
                par("k", round(3.0 / s), round(1.0 / s), round(10.0 / s)),
            ],
        },
        "column" => Starter {
            expr: "max(abs(x*cos(z*turn) - y*sin(z*turn)), abs(x*sin(z*turn) + y*cos(z*turn))) - w",
            scale: 0.6,
            params: vec![par("w", round(s * 0.4), 0.0, round(s * 0.7)), par("turn", round(1.5 / s), 0.0, round(5.0 / s))],
        },
        "terraces" => Starter {
            expr: "z - floor(noise(x*k, y*k, 0.5) * n) / n * h",
            scale: 0.5,
            params: vec![
                par("k", round(1.5 / s), round(0.5 / s), round(5.0 / s)),
                par("h", round(s * 0.7), 0.0, round(s)),
                par("n", 4.0, 1.0, 12.0),
            ],
        },
        _ => Starter { expr: "length(x, y, z) - r", scale: 1.0, params: vec![par("r", round(s * 0.8), 0.0, round(s))] },
    }
}
