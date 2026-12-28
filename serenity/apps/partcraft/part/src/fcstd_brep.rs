//! fcstd/brep.js (0.17.0): the text form of an OpenCascade boundary representation ("CASCADE Topology V1/V2/V3", the
//! `.brp` entries of an `.FCStd` file) read into plain tables. The curves on surfaces, 3D polygons and stored
//! triangulations are read over. The text is untrusted: every count is limited by the length of the text, and anything
//! unreadable is an error (`ccfc.err.shape_bad` with the reason in `what`).

use crate::js;
use serde_json::{Map, Value, json};

/// `FcError('ccfc.err.shape_bad', { what })`.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeBad {
    pub what: String,
}

type R<T> = Result<T, ShapeBad>;

fn bad<T>(what: &str) -> R<T> {
    Err(ShapeBad { what: what.to_string() })
}

/// Upper bound on the tokens (`MAX_TOKENS`).
pub const MAX_TOKENS: f64 = 20e6;

/// A 3 x 4 matrix, row major; `None` is the identity.
pub type Mat = Option<[f64; 12]>;

fn js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{000b}' | '\u{000c}' | '\r' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `mulM(a, b)`.
pub fn mul_m(a: &Mat, b: &Mat) -> Mat {
    let (a, b) = match (a, b) {
        (None, _) => return *b,
        (_, None) => return *a,
        (Some(a), Some(b)) => (a, b),
    };
    let mut r = [0.0; 12];
    for i in 0..3 {
        for j in 0..4 {
            r[i * 4 + j] = a[i * 4] * b[j] + a[i * 4 + 1] * b[4 + j] + a[i * 4 + 2] * b[8 + j] + if j == 3 { a[i * 4 + 3] } else { 0.0 };
        }
    }
    Some(r)
}

/// `invert(m)`: `Err` when the matrix has no inverse ("location has no inverse").
pub fn invert(m: &Mat) -> R<Mat> {
    let Some(m) = m else { return Ok(None) };
    let [a, b, c, x, d, e, f, y, g, h, i, z] = *m;
    let aa = e * i - f * h;
    let bb = f * g - d * i;
    let cc = d * h - e * g;
    let det = a * aa + b * bb + c * cc;
    if det.abs().partial_cmp(&1e-30) != Some(std::cmp::Ordering::Greater) {
        return bad("location has no inverse");
    }
    let mut r = [
        aa / det,
        (c * h - b * i) / det,
        (b * f - c * e) / det,
        0.0,
        bb / det,
        (a * i - c * g) / det,
        (c * d - a * f) / det,
        0.0,
        cc / det,
        (b * g - a * h) / det,
        (a * e - b * d) / det,
        0.0,
    ];
    r[3] = -(r[0] * x + r[1] * y + r[2] * z);
    r[7] = -(r[4] * x + r[5] * y + r[6] * z);
    r[11] = -(r[8] * x + r[9] * y + r[10] * z);
    Ok(Some(r))
}

/// `movePoint(m, p)`.
pub fn move_point(m: &Mat, p: [f64; 3]) -> [f64; 3] {
    match m {
        None => p,
        Some(m) => [
            m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
            m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
            m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
        ],
    }
}

/// `moveDir(m, d)`: the rotation part only.
pub fn move_dir(m: &Mat, d: [f64; 3]) -> [f64; 3] {
    match m {
        None => d,
        Some(m) => {
            [m[0] * d[0] + m[1] * d[1] + m[2] * d[2], m[4] * d[0] + m[5] * d[1] + m[6] * d[2], m[8] * d[0] + m[9] * d[1] + m[10] * d[2]]
        }
    }
}

/// `scaleOf(m)`: the cube root of the determinant's size.
pub fn scale_of(m: &Mat) -> f64 {
    match m {
        None => 1.0,
        Some(m) => {
            (m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8]) + m[2] * (m[4] * m[9] - m[5] * m[8])).abs().cbrt()
        }
    }
}

fn mat_value(m: &Mat) -> Value {
    match m {
        None => Value::Null,
        Some(m) => json!(m.to_vec()),
    }
}

struct Tokens {
    raw: Vec<String>,
    /// `raw.length` of the JS (empty pieces from leading and trailing white space count).
    count: usize,
    at: usize,
    pushed: Vec<String>,
}

fn cont_split(t: &str) -> Option<(&str, &str)> {
    for suffix in ["C0", "C1", "C2", "C3", "CN", "G1", "G2"] {
        if let Some(num) = t.strip_suffix(suffix) {
            let digits = num.strip_prefix('-').unwrap_or(num);
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return Some((num, suffix));
            }
        }
    }
    None
}

impl Tokens {
    fn new(text: &str) -> Tokens {
        let mut raw = Vec::new();
        let mut pieces = 1usize;
        let mut cur = String::new();
        let mut in_ws = false;
        for c in text.chars() {
            if js_ws(c) {
                if !in_ws {
                    in_ws = true;
                    pieces += 1;
                    if !cur.is_empty() {
                        raw.push(std::mem::take(&mut cur));
                    }
                }
            } else {
                in_ws = false;
                cur.push(c);
            }
        }
        if !cur.is_empty() {
            raw.push(cur);
        }
        Tokens { raw, count: pieces, at: 0, pushed: Vec::new() }
    }
    fn peek(&self) -> Option<&str> {
        if let Some(p) = self.pushed.last() {
            return Some(p);
        }
        self.raw.get(self.at).map(String::as_str)
    }
    fn next(&mut self) -> R<String> {
        if let Some(p) = self.pushed.pop() {
            return Ok(p);
        }
        let Some(t) = self.raw.get(self.at) else { return bad("cut short") };
        self.at += 1;
        if let Some((num, suffix)) = cont_split(t) {
            let (num, suffix) = (num.to_string(), suffix.to_string());
            self.pushed.push(suffix);
            return Ok(num);
        }
        Ok(t.clone())
    }
}

/// A knot list: knots and multiplicities.
struct Knots {
    k: Vec<f64>,
    m: Vec<f64>,
}

struct Parser {
    tk: Tokens,
}

impl Parser {
    fn word(&mut self, w: &str) -> R<()> {
        let t = self.tk.next()?;
        if t != w {
            return bad(&format!("expected {w}"));
        }
        Ok(())
    }
    fn real(&mut self) -> R<f64> {
        let t = self.tk.next()?;
        let v = js::str_num(&t);
        if !v.is_finite() {
            return bad("number");
        }
        Ok(v)
    }
    fn int(&mut self) -> R<f64> {
        let v = self.real()?;
        if !js::is_integer(v) {
            return bad("integer");
        }
        Ok(v)
    }
    fn count(&mut self) -> R<usize> {
        let n = self.int()?;
        if n < 0.0 || n > self.tk.count as f64 {
            return bad("count");
        }
        Ok(n as usize)
    }
    fn p3(&mut self) -> R<Vec<f64>> {
        let a = self.real()?;
        let b = self.real()?;
        let c = self.real()?;
        Ok(vec![a, b, c])
    }
    fn p2(&mut self) -> R<Vec<f64>> {
        let a = self.real()?;
        let b = self.real()?;
        Ok(vec![a, b])
    }
    fn pt(&mut self, dim: usize) -> R<Vec<f64>> {
        if dim == 3 { self.p3() } else { self.p2() }
    }
    fn reals(&mut self, n: usize) -> R<()> {
        for _ in 0..n {
            self.real()?;
        }
        Ok(())
    }
    fn poles(&mut self, n: usize, dim: usize, rational: bool) -> R<(Vec<Value>, Option<Vec<Value>>)> {
        let mut p = Vec::new();
        let mut w: Option<Vec<Value>> = if rational { Some(Vec::new()) } else { None };
        for _ in 0..n {
            let mut q = Vec::new();
            for _ in 0..dim {
                q.push(self.real()?);
            }
            p.push(json!(q));
            if let Some(w) = w.as_mut() {
                w.push(json!(self.real()?));
            }
        }
        Ok((p, w))
    }
    fn knots(&mut self, n: usize) -> R<Knots> {
        let mut k = Vec::new();
        let mut m = Vec::new();
        for _ in 0..n {
            k.push(self.real()?);
            let mm = self.int()?;
            if !(1.0..=100.0).contains(&mm) {
                return bad("multiplicity");
            }
            m.push(mm);
        }
        Ok(Knots { k, m })
    }
    fn axes(&mut self, dim: usize) -> R<Map<String, Value>> {
        let mut o = Map::new();
        if dim == 3 {
            o.insert("o".into(), json!(self.p3()?));
            o.insert("n".into(), json!(self.p3()?));
            o.insert("x".into(), json!(self.p3()?));
            o.insert("y".into(), json!(self.p3()?));
        } else {
            o.insert("o".into(), json!(self.p2()?));
            o.insert("x".into(), json!(self.p2()?));
            o.insert("y".into(), json!(self.p2()?));
        }
        Ok(o)
    }
    fn curve(&mut self, dim: usize, depth: usize) -> R<Value> {
        if depth > 8 {
            return bad("nesting");
        }
        let kind = self.int()?;
        let mut o: Map<String, Value> = Map::new();
        let set = |o: &mut Map<String, Value>, k: &str, v: Value| {
            o.insert(k.to_string(), v);
        };
        match kind as i64 {
            1 => {
                set(&mut o, "t", json!("line"));
                let a = self.pt(dim)?;
                let b = self.pt(dim)?;
                set(&mut o, "o", json!(a));
                set(&mut o, "d", json!(b));
            }
            2 => {
                set(&mut o, "t", json!("circle"));
                o.extend(self.axes(dim)?);
                set(&mut o, "r", json!(self.real()?));
            }
            3 | 5 => {
                set(&mut o, "t", json!(if kind == 3.0 { "ellipse" } else { "hyperbola" }));
                o.extend(self.axes(dim)?);
                let a = self.real()?;
                let b = self.real()?;
                set(&mut o, "a", json!(a));
                set(&mut o, "b", json!(b));
            }
            4 => {
                set(&mut o, "t", json!("parabola"));
                o.extend(self.axes(dim)?);
                set(&mut o, "f", json!(self.real()?));
            }
            6 => {
                let rat = self.int()?;
                let p = self.count()?;
                let (pp, w) = self.poles(p + 1, dim, rat != 0.0)?;
                set(&mut o, "t", json!("bspline"));
                set(&mut o, "p", json!(p));
                set(&mut o, "P", json!(pp));
                set(&mut o, "W", json!(w));
                let mut u = vec![0.0; p + 1];
                u.extend(vec![1.0; p + 1]);
                set(&mut o, "U", json!(u));
            }
            7 => {
                let rat = self.int()?;
                let periodic = self.int()?;
                let p = self.count()?;
                let np = self.count()?;
                let nk = self.count()?;
                let (pp, w) = self.poles(np, dim, rat != 0.0)?;
                let k = self.knots(nk)?;
                let (pu, wu, u) = unwrap(pp, w, &k.k, &k.m, p, periodic != 0.0)?;
                set(&mut o, "t", json!("bspline"));
                set(&mut o, "p", json!(p));
                set(&mut o, "P", json!(pu));
                set(&mut o, "W", json!(wu));
                set(&mut o, "U", json!(u));
            }
            8 => {
                let a = self.real()?;
                let b = self.real()?;
                let base = self.curve(dim, depth + 1)?;
                set(&mut o, "t", json!("trimmed"));
                set(&mut o, "a", json!(a));
                set(&mut o, "b", json!(b));
                set(&mut o, "base", base);
            }
            9 => {
                let d = self.real()?;
                let dir = if dim == 3 { json!(self.p3()?) } else { Value::Null };
                let base = self.curve(dim, depth + 1)?;
                set(&mut o, "t", json!("offset"));
                set(&mut o, "d", json!(d));
                set(&mut o, "dir", dir);
                set(&mut o, "base", base);
            }
            _ => return bad(&format!("curve kind {}", js::num_str(kind))),
        }
        Ok(Value::Object(o))
    }
    fn ax(&mut self) -> R<Map<String, Value>> {
        let mut o = Map::new();
        o.insert("o".into(), json!(self.p3()?));
        o.insert("z".into(), json!(self.p3()?));
        o.insert("x".into(), json!(self.p3()?));
        o.insert("y".into(), json!(self.p3()?));
        Ok(o)
    }
    fn surface(&mut self, depth: usize) -> R<Value> {
        if depth > 8 {
            return bad("nesting");
        }
        let kind = self.int()?;
        let mut o: Map<String, Value> = Map::new();
        match kind as i64 {
            1 => {
                o.insert("t".into(), json!("plane"));
                o.extend(self.ax()?);
            }
            2 => {
                o.insert("t".into(), json!("cylinder"));
                o.extend(self.ax()?);
                o.insert("r".into(), json!(self.real()?));
            }
            3 => {
                o.insert("t".into(), json!("cone"));
                o.extend(self.ax()?);
                let r = self.real()?;
                let angle = self.real()?;
                o.insert("r".into(), json!(r));
                o.insert("angle".into(), json!(angle));
            }
            4 => {
                o.insert("t".into(), json!("sphere"));
                o.extend(self.ax()?);
                o.insert("r".into(), json!(self.real()?));
            }
            5 => {
                o.insert("t".into(), json!("torus"));
                o.extend(self.ax()?);
                let big = self.real()?;
                let small = self.real()?;
                o.insert("R".into(), json!(big));
                o.insert("r".into(), json!(small));
            }
            6 => {
                let d = self.p3()?;
                let base = self.curve(3, 0)?;
                o.insert("t".into(), json!("extrusion"));
                o.insert("d".into(), json!(d));
                o.insert("base".into(), base);
            }
            7 => {
                let oo = self.p3()?;
                let d = self.p3()?;
                let base = self.curve(3, 0)?;
                o.insert("t".into(), json!("revolution"));
                o.insert("o".into(), json!(oo));
                o.insert("d".into(), json!(d));
                o.insert("base".into(), base);
            }
            8 => {
                let ur = self.int()?;
                let vr = self.int()?;
                let pu = self.count()?;
                let pv = self.count()?;
                if (pu as f64 + 1.0) * (pv as f64 + 1.0) > 10000.0 {
                    return bad("poles");
                }
                let rational = ur != 0.0 || vr != 0.0;
                let mut p = Vec::new();
                let mut w: Option<Vec<Value>> = if rational { Some(Vec::new()) } else { None };
                for _ in 0..=pu {
                    let (q, qw) = self.poles(pv + 1, 3, rational)?;
                    p.push(json!(q));
                    if let (Some(w), Some(qw)) = (w.as_mut(), qw) {
                        w.push(json!(qw));
                    }
                }
                let ub = |n: usize| {
                    let mut u = vec![0.0; n + 1];
                    u.extend(vec![1.0; n + 1]);
                    u
                };
                o.insert("t".into(), json!("bspline"));
                o.insert("pu".into(), json!(pu));
                o.insert("pv".into(), json!(pv));
                o.insert("P".into(), json!(p));
                o.insert("W".into(), json!(w));
                o.insert("U".into(), json!(ub(pu)));
                o.insert("V".into(), json!(ub(pv)));
            }
            9 => {
                let ur = self.int()?;
                let vr = self.int()?;
                let uper = self.int()?;
                let vper = self.int()?;
                let pu = self.count()?;
                let pv = self.count()?;
                let nu = self.count()?;
                let nv = self.count()?;
                let nku = self.count()?;
                let nkv = self.count()?;
                if (nu as f64) * (nv as f64) > 250000.0 {
                    return bad("poles");
                }
                let rational = ur != 0.0 || vr != 0.0;
                let mut p: Vec<Value> = Vec::new();
                let mut w: Option<Vec<Value>> = if rational { Some(Vec::new()) } else { None };
                for _ in 0..nu {
                    let (q, qw) = self.poles(nv, 3, rational)?;
                    p.push(json!(q));
                    if let (Some(w), Some(qw)) = (w.as_mut(), qw) {
                        w.push(json!(qw));
                    }
                }
                let ku = self.knots(nku)?;
                let kv = self.knots(nkv)?;
                let (p1, w1, u) = unwrap(p, w, &ku.k, &ku.m, pu, uper != 0.0)?;
                let mut vk: Option<Vec<f64>> = None;
                let mut p2: Vec<Value> = Vec::new();
                let mut w2: Option<Vec<Value>> = if w1.is_some() { Some(Vec::new()) } else { None };
                for a in 0..p1.len() {
                    let row: Vec<Value> = p1.get(a).and_then(Value::as_array).cloned().unwrap_or_default();
                    let wrow: Option<Vec<Value>> = match &w1 {
                        Some(w) => Some(w.get(a).and_then(Value::as_array).cloned().unwrap_or_default()),
                        None => None,
                    };
                    let (pr, wr, uu) = unwrap(row, wrow, &kv.k, &kv.m, pv, vper != 0.0)?;
                    p2.push(json!(pr));
                    if let Some(w2) = w2.as_mut() {
                        w2.push(json!(wr));
                    }
                    vk = Some(uu);
                }
                o.insert("t".into(), json!("bspline"));
                o.insert("pu".into(), json!(pu));
                o.insert("pv".into(), json!(pv));
                o.insert("P".into(), json!(p2));
                o.insert("W".into(), json!(w2));
                o.insert("U".into(), json!(u));
                o.insert("V".into(), json!(vk));
            }
            10 => {
                let r = [self.real()?, self.real()?, self.real()?, self.real()?];
                let base = self.surface(depth + 1)?;
                o.insert("t".into(), json!("trimmed"));
                o.insert("r".into(), json!(r.to_vec()));
                o.insert("base".into(), base);
            }
            11 => {
                let d = self.real()?;
                let base = self.surface(depth + 1)?;
                o.insert("t".into(), json!("offset"));
                o.insert("d".into(), json!(d));
                o.insert("base".into(), base);
            }
            _ => return bad(&format!("surface kind {}", js::num_str(kind))),
        }
        Ok(Value::Object(o))
    }
}

/// A periodic B-spline as the equal unperiodic one: flat knots carried one period past each end, the first poles again
/// at the end. `p` is a list (points, or rows of points). Returns the poles, the weights and the flat knots.
#[allow(clippy::type_complexity)]
pub fn unwrap(
    p: Vec<Value>,
    w: Option<Vec<Value>>,
    k: &[f64],
    m: &[f64],
    deg: usize,
    periodic: bool,
) -> R<(Vec<Value>, Option<Vec<Value>>, Vec<f64>)> {
    let mut flat: Vec<f64> = Vec::new();
    for (i, kk) in k.iter().enumerate() {
        let mm = m.get(i).copied().unwrap_or(0.0) as usize;
        for _ in 0..mm {
            flat.push(*kk);
        }
    }
    if !periodic {
        return Ok((p, w, flat));
    }
    let (Some(kl), Some(k0), Some(ml), Some(m0)) = (k.last(), k.first(), m.last(), m.first()) else {
        return bad("periodic spline");
    };
    let t = kl - k0;
    let first = *m0 as i64;
    let n = flat.len() as i64 - *ml as i64;
    let extra = deg as i64 + 1 - first;
    if n != p.len() as i64 || extra < 0 || t.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || n <= 0 {
        return bad("periodic spline");
    }
    let base: Vec<f64> = flat.iter().take(n as usize).copied().collect();
    let at = |i: i64| base.get(i as usize).copied().unwrap_or(f64::NAN);
    let mut u: Vec<f64> = Vec::new();
    let mut kk = extra;
    while kk >= 1 {
        let ceil = (kk + n - 1) / n;
        u.push(at(((n - kk) % n + n) % n) - t * ceil as f64);
        kk -= 1;
    }
    u.extend(flat.iter());
    for kk in 0..extra {
        u.push(at((first + kk) % n) + t * (1 + (first + kk) / n) as f64);
    }
    let mut p2 = p.clone();
    let mut w2 = w.clone();
    for kk in 0..extra {
        let i = (kk % n) as usize;
        p2.push(p.get(i).cloned().unwrap_or(Value::Null));
        if let (Some(w2), Some(w)) = (w2.as_mut(), w.as_ref()) {
            w2.push(w.get(i).cloned().unwrap_or(Value::Null));
        }
    }
    Ok((p2, w2, u))
}

fn utf16_prefix(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

/// `parseBrep(text)`: `{ version, locations, curves, surfaces, shapes, root, triangulations }`.
pub fn parse_brep(text: &str) -> R<Value> {
    // /CASCADE Topology V([123])/ in the first 400 UTF-16 units
    let head = utf16_prefix(text, 400);
    let key = "CASCADE Topology V";
    let mut found: Option<(usize, f64)> = None;
    let mut from = 0;
    while let Some(i) = head.get(from..).and_then(|s| s.find(key)) {
        let at = from + i;
        let c = head.get(at + key.len()..).and_then(|s| s.chars().next());
        if let Some(c @ '1'..='3') = c {
            found = Some((at, f64::from(c as u32 - '0' as u32)));
            break;
        }
        from = at + 1;
    }
    let Some((vm_index, version)) = found else { return bad("not a shape file") };
    let Some(start) = text.get(vm_index..).and_then(|s| s.find("Locations")).map(|i| i + vm_index) else {
        return bad("no locations");
    };
    let mut ps = Parser { tk: Tokens::new(text.get(start..).unwrap_or("")) };

    // ---- locations
    ps.word("Locations")?;
    let mut locations: Vec<Mat> = vec![None];
    let nl = ps.count()?;
    for n in 1..=nl {
        let kind = ps.int()?;
        if kind == 1.0 {
            let mut m = [0.0; 12];
            for slot in m.iter_mut() {
                *slot = ps.real()?;
            }
            locations.push(Some(m));
        } else if kind == 2.0 {
            let mut m: Mat = None;
            let mut guard = 0;
            loop {
                let j = ps.int()?;
                if j == 0.0 {
                    break;
                }
                let pw = ps.int()?;
                if j < 1.0 || j >= n as f64 || guard > 1000 || pw.abs() > 64.0 {
                    return bad("location");
                }
                let mut b = locations.get(j as usize).copied().unwrap_or(None);
                if pw < 0.0 {
                    b = invert(&b)?;
                }
                for _ in 0..(pw.abs() as usize) {
                    m = mul_m(&b, &m);
                }
                guard += 1;
            }
            locations.push(m);
        } else {
            return bad("location kind");
        }
    }

    // ---- 2D curves (read over), 3D curves
    ps.word("Curve2ds")?;
    for _ in 0..ps.count()? {
        ps.curve(2, 0)?;
    }
    ps.word("Curves")?;
    let mut curves: Vec<Value> = vec![Value::Null];
    for _ in 0..ps.count()? {
        curves.push(ps.curve(3, 0)?);
    }
    ps.word("Polygon3D")?;
    for _ in 0..ps.count()? {
        let nn = ps.count()?;
        let par = ps.int()?;
        ps.real()?;
        ps.reals(3 * nn)?;
        if par != 0.0 {
            ps.reals(nn)?;
        }
    }
    ps.word("PolygonOnTriangulations")?;
    for _ in 0..ps.count()? {
        let nn = ps.count()?;
        ps.reals(nn)?;
        ps.word("p")?;
        ps.real()?;
        if ps.int()? != 0.0 {
            ps.reals(nn)?;
        }
    }
    ps.word("Surfaces")?;
    let mut surfaces: Vec<Value> = vec![Value::Null];
    for _ in 0..ps.count()? {
        surfaces.push(ps.surface(0)?);
    }
    ps.word("Triangulations")?;
    let triangulations = ps.count()?;
    for _ in 0..triangulations {
        let nn = ps.count()?;
        let nt = ps.count()?;
        let par = ps.int()?;
        let normals = if version >= 3.0 { ps.int()? } else { 0.0 };
        ps.real()?;
        ps.reals(3 * nn)?;
        if par != 0.0 {
            ps.reals(2 * nn)?;
        }
        ps.reals(3 * nt)?;
        if normals != 0.0 {
            ps.reals(3 * nn)?;
        }
    }

    // ---- shapes: numbered backwards from the end, so a sub-shape is always already read
    ps.word("TShapes")?;
    let ns = ps.count()?;
    let nloc = locations.len();
    let nsurf = surfaces.len();
    let ncurves = curves.len();
    let mut shapes: Vec<Value> = Vec::new();
    fn shape_ref(ps: &mut Parser, tok: &str, at: usize, ns: usize, nloc: usize) -> R<Value> {
        let o = tok.chars().next();
        if !matches!(o, Some('+' | '-' | 'i' | 'e')) {
            return bad("orientation");
        }
        let o = o.unwrap_or('+');
        let num = js::str_num(tok.get(1..).unwrap_or(""));
        let i = ns as f64 - num;
        let loc = ps.int()?;
        if !js::is_integer(num) || i < 0.0 || i >= at as f64 || loc < 0.0 || loc >= nloc as f64 {
            return bad("shape reference");
        }
        Ok(json!({ "i": i, "o": o.to_string(), "loc": loc }))
    }
    let loc_no = |ps: &mut Parser| -> R<f64> {
        let l = ps.int()?;
        if l < 0.0 || l >= nloc as f64 {
            return bad("location reference");
        }
        Ok(l)
    };
    for n in 0..ns {
        let ty = ps.tk.next()?;
        let mut rec: Map<String, Value> = Map::new();
        rec.insert("type".into(), json!(ty));
        if ty == "Ve" {
            rec.insert("tol".into(), json!(ps.real()?));
            rec.insert("p".into(), json!(ps.p3()?));
            let mut guard = 0;
            loop {
                if guard > 10000 {
                    return bad("vertex");
                }
                guard += 1;
                ps.real()?;
                let k = ps.int()?;
                if k == 0.0 {
                    break;
                }
                if k == 1.0 {
                    ps.int()?;
                    ps.int()?;
                } else if k == 2.0 {
                    ps.int()?;
                    ps.int()?;
                    ps.int()?;
                } else if k == 3.0 {
                    ps.real()?;
                    ps.int()?;
                    ps.int()?;
                } else {
                    return bad("vertex data");
                }
            }
        } else if ty == "Ed" {
            rec.insert("tol".into(), json!(ps.real()?));
            ps.int()?;
            ps.int()?;
            rec.insert("degenerate".into(), json!(ps.int()? == 1.0));
            let mut guard = 0;
            loop {
                if guard > 10000 {
                    return bad("edge");
                }
                guard += 1;
                let k = ps.int()?;
                if k == 0.0 {
                    break;
                }
                if k == 1.0 {
                    let c = ps.int()?;
                    let loc = loc_no(&mut ps)?;
                    let a = ps.real()?;
                    let b = ps.real()?;
                    if c > 0.0 && c < ncurves as f64 {
                        rec.insert("curve".into(), json!({ "c": c, "loc": loc, "a": a, "b": b }));
                    }
                } else if k == 2.0 {
                    ps.int()?;
                    ps.int()?;
                    ps.int()?;
                    ps.real()?;
                    ps.real()?;
                    if version >= 2.0 {
                        ps.reals(4)?;
                    }
                } else if k == 3.0 {
                    ps.int()?;
                    ps.int()?;
                    ps.tk.next()?;
                    ps.int()?;
                    ps.int()?;
                    ps.real()?;
                    ps.real()?;
                    if version >= 2.0 {
                        ps.reals(4)?;
                    }
                } else if k == 4.0 {
                    ps.tk.next()?;
                    ps.reals(4)?;
                } else if k == 5.0 {
                    ps.reals(2)?;
                } else if k == 6.0 {
                    ps.reals(3)?;
                } else if k == 7.0 {
                    ps.reals(4)?;
                } else {
                    return bad("edge data");
                }
            }
        } else if ty == "Fa" {
            ps.int()?;
            rec.insert("tol".into(), json!(ps.real()?));
            let surface = ps.int()?;
            rec.insert("surface".into(), json!(surface));
            let l = loc_no(&mut ps)?;
            rec.insert("loc".into(), json!(l));
            if surface < 0.0 || surface >= nsurf as f64 {
                return bad("surface reference");
            }
            if ps.tk.peek() == Some("2") {
                ps.tk.next()?;
                ps.int()?;
            }
        } else if !["Wi", "Sh", "So", "CS", "Co"].contains(&ty.as_str()) {
            return bad(&format!("shape type {}", utf16_prefix(&ty, 12)));
        }
        let flags = ps.tk.next()?;
        let fb = flags.as_bytes();
        if fb.len() != 7 || !fb.iter().all(|b| *b == b'0' || *b == b'1') {
            return bad("shape flags");
        }
        rec.insert("closed".into(), json!(fb.get(4) == Some(&b'1')));
        let mut subs: Vec<Value> = Vec::new();
        let mut guard = 0;
        loop {
            let t = ps.tk.next()?;
            if t == "*" {
                break;
            }
            if guard > 200000 {
                return bad("sub-shapes");
            }
            guard += 1;
            subs.push(shape_ref(&mut ps, &t, n, ns, nloc)?);
        }
        rec.insert("subs".into(), json!(subs));
        shapes.push(Value::Object(rec));
    }
    let mut root = Value::Null;
    if ns > 0 {
        let t = ps.tk.next()?;
        if t != "*" {
            root = shape_ref(&mut ps, &t, ns, ns, nloc)?;
        }
    }
    Ok(json!({
        "version": version,
        "locations": locations.iter().map(mat_value).collect::<Vec<_>>(),
        "curves": curves,
        "surfaces": surfaces,
        "shapes": shapes,
        "root": root,
        "triangulations": triangulations,
    }))
}
