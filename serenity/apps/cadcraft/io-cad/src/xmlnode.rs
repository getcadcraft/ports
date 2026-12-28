//! cvt2d/xml.js (0.17.0): a small, safe XML reader for the file readers (no DOCTYPE entity expansion). Names come without their
//! namespace prefix, attribute names too.
//!
//!   [`parse_xml`] text -> the root element (the document element when there is one, else a `#root` holding the pieces)
//!   [`Node::kid`] / [`Node::kids`] / [`all`]  a direct child, the direct children, every descendant called a name
//!   [`num`]  `parseFloat` that gives a default for what is not a finite number
//!
//! Differences from the JS: a numeric character reference to a lone UTF-16 surrogate (`&#xD800;`) reads as U+FFFD (a Rust string
//! holds none); elements nested deeper than [`MAX_DEPTH`] are refused (the JS has no limit and would run out of stack).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use crate::jsv::parse_float;
use cc_cad::js;

/// The most elements `parse_xml` reads (`MAX_NODES`).
pub const MAX_NODES: usize = 3_000_000;
/// The deepest nesting `parse_xml` reads.
pub const MAX_DEPTH: usize = 5000;

/// An element: its local name, attributes (local names; a later one of the same name wins), children and text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}
impl Node {
    /// `node.attrs[name]`
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    /// `kid(node, name)`
    pub fn kid(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    /// `kids(node, name)`
    pub fn kids(&self, name: &str) -> Vec<&Node> {
        self.children.iter().filter(|c| c.name == name).collect()
    }
}
/// `all(node, name)`: every descendant element called `name`, in document order.
pub fn all<'a>(node: &'a Node, name: &str, out: &mut Vec<&'a Node>) {
    for c in &node.children {
        if c.name == name {
            out.push(c);
        }
        all(c, name, out);
    }
}
/// `num(v, d)`: `parseFloat(v)` when it is a finite number, else `d`.
pub fn num(v: Option<&str>, d: f64) -> f64 {
    let x = v.map_or(f64::NAN, parse_float);
    if x.is_finite() { x } else { d }
}

/// Why `parse_xml` refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XmlError {
    /// more than [`MAX_NODES`] elements (`xml.big`)
    Big,
    /// nested deeper than [`MAX_DEPTH`]
    Deep,
    /// a character reference to a code point that does not exist (the JS throws a RangeError)
    BadRef,
}

fn local(n: &str) -> &str {
    n.rfind(':').and_then(|i| n.get(i + 1..)).unwrap_or(n)
}
fn find(b: &[u8], pat: &[u8], from: usize) -> Option<usize> {
    if from > b.len() {
        return None;
    }
    b.get(from..)?.windows(pat.len()).position(|w| w == pat).map(|p| p + from)
}
/// The text with its `&...;` references replaced: `&amp; &lt; &gt; &quot; &apos;`, `&#nn;`, `&#xhh;`; others stay as written.
fn unesc(s: &str) -> Result<String, XmlError> {
    if !s.contains('&') {
        return Ok(s.to_string());
    }
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        if b.get(i) != Some(&b'&') {
            i += 1;
            continue;
        }
        // &(#x[0-9a-fA-F]+|#\d+|[a-z]+);
        let rest = b.get(i + 1..).unwrap_or(&[]);
        let (kind, n) = if rest.starts_with(b"#x") {
            (1, rest.get(2..).unwrap_or(&[]).iter().take_while(|c| c.is_ascii_hexdigit()).count())
        } else if rest.first() == Some(&b'#') {
            (2, rest.get(1..).unwrap_or(&[]).iter().take_while(|c| c.is_ascii_digit()).count())
        } else {
            (3, rest.iter().take_while(|c| c.is_ascii_lowercase()).count())
        };
        let head = if kind == 1 { 2 } else { usize::from(kind == 2) };
        if n > 0 && rest.get(head + n) == Some(&b';') {
            let body = s.get(i + 1 + head..i + 1 + head + n).unwrap_or("");
            let rep: Option<String> = match kind {
                1 | 2 => {
                    let mut v = 0.0f64;
                    for c in body.chars() {
                        v = v * if kind == 1 { 16.0 } else { 10.0 } + f64::from(c.to_digit(16).unwrap_or(0));
                    }
                    if v > 1_114_111.0 {
                        return Err(XmlError::BadRef);
                    }
                    Some(char::from_u32(v as u32).unwrap_or('\u{fffd}').to_string())
                }
                _ => match body {
                    "amp" => Some("&".into()),
                    "lt" => Some("<".into()),
                    "gt" => Some(">".into()),
                    "quot" => Some("\"".into()),
                    "apos" => Some("'".into()),
                    _ => None,
                },
            };
            if let Some(r) = rep {
                out.push_str(s.get(last..i).unwrap_or(""));
                out.push_str(&r);
                i += 1 + head + n + 1;
                last = i;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(s.get(last..).unwrap_or(""));
    Ok(out)
}
// `([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')` over the rest of a start tag
fn attrs_of(rest: &str, out: &mut Vec<(String, String)>) -> Result<(), XmlError> {
    let cs: Vec<(usize, char)> = rest.char_indices().collect();
    let at = |k: usize| cs.get(k).map(|x| x.1);
    let pos = |k: usize| cs.get(k).map_or(rest.len(), |x| x.0);
    let mut k = 0;
    while k < cs.len() {
        let c = at(k).unwrap_or(' ');
        if js::is_ws(c) || c == '=' {
            k += 1;
            continue;
        }
        let mut e = k;
        while at(e).is_some_and(|c| !js::is_ws(c) && c != '=') {
            e += 1;
        }
        let mut m = e;
        while at(m).is_some_and(js::is_ws) {
            m += 1;
        }
        let mut ok = false;
        if at(m) == Some('=') {
            m += 1;
            while at(m).is_some_and(js::is_ws) {
                m += 1;
            }
            if let Some(q) = at(m).filter(|q| *q == '"' || *q == '\'') {
                let mut z = m + 1;
                while at(z).is_some_and(|c| c != q) {
                    z += 1;
                }
                if at(z) == Some(q) {
                    let name = local(rest.get(pos(k)..pos(e)).unwrap_or("")).to_string();
                    let val = unesc(rest.get(pos(m + 1)..pos(z)).unwrap_or(""))?;
                    match out.iter_mut().find(|a| a.0 == name) {
                        Some(a) => a.1 = val,
                        None => out.push((name, val)),
                    }
                    k = z + 1;
                    ok = true;
                }
            }
        }
        if !ok {
            k = e.max(k + 1);
        }
    }
    Ok(())
}

/// `parseXml(text)`
pub fn parse_xml(text: &str) -> Result<Node, XmlError> {
    let b = text.as_bytes();
    let n = b.len();
    let mut stack: Vec<Node> = vec![Node { name: "#root".into(), ..Node::default() }];
    let mut i = 0;
    let mut nodes = 0usize;
    let pop = |stack: &mut Vec<Node>| {
        if stack.len() > 1
            && let Some(done) = stack.pop()
            && let Some(top) = stack.last_mut()
        {
            top.children.push(done);
        }
    };
    while i < n {
        let Some(lt) = b.get(i..).and_then(|t| t.iter().position(|c| *c == b'<')).map(|p| p + i) else { break };
        if lt > i {
            let t = text.get(i..lt).unwrap_or("");
            if !js::trim(t).is_empty()
                && let Some(top) = stack.last_mut()
            {
                top.text.push_str(&unesc(t)?);
            }
        }
        let at = |k: usize| b.get(k).copied();
        if b.get(lt..).is_some_and(|t| t.starts_with(b"<!--")) {
            i = find(b, b"-->", lt + 4).map_or(n, |e| e + 3);
            continue;
        }
        if b.get(lt..).is_some_and(|t| t.starts_with(b"<![CDATA[")) {
            let e = find(b, b"]]>", lt);
            if let Some(top) = stack.last_mut() {
                top.text.push_str(text.get(lt + 9..e.unwrap_or(n).max(lt + 9)).unwrap_or(""));
            }
            i = e.map_or(n, |e| e + 3);
            continue;
        }
        if at(lt + 1) == Some(b'?') {
            i = find(b, b"?>", lt).map_or(n, |e| e + 2);
            continue;
        }
        if at(lt + 1) == Some(b'!') {
            let (mut d, mut j) = (0i64, lt);
            while j < n {
                match at(j) {
                    Some(b'<') => d += 1,
                    Some(b'>') => {
                        d -= 1;
                        if d == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            i = j + 1;
            continue;
        }
        if at(lt + 1) == Some(b'/') {
            let e = find(b, b">", lt);
            pop(&mut stack);
            i = e.map_or(n, |e| e + 1);
            continue;
        }
        // a start tag: read to the closing '>' outside quotes
        let mut j = lt + 1;
        let mut q: Option<u8> = None;
        while j < n {
            let c = at(j).unwrap_or(0);
            match q {
                Some(qq) => {
                    if c == qq {
                        q = None;
                    }
                }
                None => {
                    if c == b'"' || c == b'\'' {
                        q = Some(c);
                    } else if c == b'>' {
                        break;
                    }
                }
            }
            j += 1;
        }
        let mut body = text.get(lt + 1..j.min(n)).unwrap_or("");
        let is_self = body.ends_with('/');
        if is_self {
            body = body.get(..body.len() - 1).unwrap_or("");
        }
        let nm_len = body.find(|c: char| js::is_ws(c) || c == '/' || c == '>').unwrap_or(body.len());
        let name = local(body.get(..nm_len).unwrap_or("")).to_string();
        let mut attrs = Vec::new();
        attrs_of(body.get(nm_len..).unwrap_or(""), &mut attrs)?;
        nodes += 1;
        if nodes > MAX_NODES {
            return Err(XmlError::Big);
        }
        let node = Node { name, attrs, children: Vec::new(), text: String::new() };
        if is_self {
            if let Some(top) = stack.last_mut() {
                top.children.push(node);
            }
        } else {
            stack.push(node);
            if stack.len() > MAX_DEPTH {
                return Err(XmlError::Deep);
            }
        }
        i = j + 1;
    }
    // elements still open were already in their parents in the JS
    while stack.len() > 1 {
        pop(&mut stack);
    }
    let mut root = stack.pop().unwrap_or_default();
    if root.children.len() == 1 {
        return Ok(root.children.swap_remove(0));
    }
    Ok(root)
}
