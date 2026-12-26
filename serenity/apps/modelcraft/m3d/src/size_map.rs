//! size-map.js (MW.80) — the pure parts of the file-size map: the UTF-8 bytes of a JSON string literal, the bytes
//! `prettyJson` writes for a value, squarified box layout and `largest`. The walk over a model (`sizeTree`,
//! `defNode`) stands on `defToJSON` and the mesh's base64 form and is not here.

use crate::js::num_str;
use serde_json::Value;

/// `strBytes(s)`: bytes of a JSON string literal in UTF-8 (quotes included, escapes counted). Works on UTF-16 units
/// like the JS, so a lone surrogate (which a Rust `str` cannot hold) is counted from the code unit list.
pub fn str_bytes_units(units: &[u16]) -> f64 {
    let mut n = 2.0;
    let mut i = 0;
    while i < units.len() {
        let c = units[i];
        if c < 0x80 {
            n += if c < 0x20 {
                if matches!(c, 8 | 9 | 10 | 12 | 13) { 2.0 } else { 6.0 }
            } else if c == 34 || c == 92 {
                2.0
            } else {
                1.0
            };
        } else if c < 0x800 {
            n += 2.0;
        } else if (0xd800..0xdc00).contains(&c) && i + 1 < units.len() {
            n += 4.0;
            i += 1;
        } else {
            n += if (0xd800..0xe000).contains(&c) { 6.0 } else { 3.0 };
        }
        i += 1;
    }
    n
}
pub fn str_bytes(s: &str) -> f64 {
    let u: Vec<u16> = s.encode_utf16().collect();
    str_bytes_units(&u)
}

fn plain_num(v: &Value) -> bool {
    v.as_f64().is_some_and(f64::is_finite)
}
fn num_len(v: &Value) -> f64 {
    v.as_f64().map_or(4.0, |x| num_str(x).chars().count() as f64)
}

/// `jsonBytes(v, depth)`: the bytes `prettyJson(v)` writes for `v` on a line indented `depth`.
pub fn json_bytes(v: &Value, depth: f64) -> f64 {
    match v {
        Value::Null => 4.0,
        Value::Bool(b) => {
            if *b {
                4.0
            } else {
                5.0
            }
        }
        Value::Number(_) => num_len(v),
        Value::String(s) => str_bytes(s),
        Value::Array(a) => {
            if a.is_empty() {
                return 2.0;
            }
            if a.iter().all(plain_num) {
                let n: f64 = a.iter().map(num_len).sum();
                return n + 2.0 * (a.len() as f64 - 1.0) + 2.0;
            }
            let mut t = 2.0 + 1.0 + depth;
            for (i, x) in a.iter().enumerate() {
                t += depth + 1.0 + json_bytes(x, depth + 1.0) + if i > 0 { 2.0 } else { 0.0 };
            }
            t
        }
        Value::Object(o) => {
            let (mut t, mut k) = (0.0, 0.0);
            for (key, x) in o {
                t += depth + 1.0 + str_bytes(key) + 2.0 + json_bytes(x, depth + 1.0) + if k > 0.0 { 2.0 } else { 0.0 };
                k += 1.0;
            }
            if k > 0.0 { t + 2.0 + 1.0 + depth } else { 2.0 }
        }
    }
}

/// `lineBytes(key, v, depth)`: one property line `"key": value,\n`.
pub fn line_bytes(key: &str, v: &Value, depth: f64) -> f64 {
    depth + str_bytes(key) + 2.0 + json_bytes(v, depth) + 2.0
}

/// A box of the layout: index into the values and its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Box4 {
    pub i: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// `squarify(values, x, y, w, h)`: Bruls–Huizing–van Wijk, `values` large → small.
pub fn squarify(values: &[f64], mut x: f64, mut y: f64, mut w: f64, mut h: f64) -> Vec<Box4> {
    let total: f64 = values.iter().sum();
    if !(total > 0.0) || !(w > 0.0) || !(h > 0.0) {
        return values.iter().enumerate().map(|(i, _)| Box4 { i, x, y, w: 0.0, h: 0.0 }).collect();
    }
    let scale = (w * h) / total;
    let mut out = Vec::new();
    let mut i = 0;
    while i < values.len() {
        let short = w.min(h);
        let horiz = w >= h;
        let mut row: Vec<f64> = Vec::new();
        let (mut row_sum, mut best) = (0.0, f64::INFINITY);
        let ratio = |r: &[f64], s: f64| {
            let (mut mx, mut mn) = (0.0f64, f64::INFINITY);
            for v in r {
                mx = mx.max(*v);
                mn = mn.min(*v);
            }
            let sd = short * short;
            let a = s * scale;
            ((sd * mx * scale) / (a * a)).max((a * a) / (sd * mn * scale))
        };
        while i < values.len() {
            let v = values[i];
            let mut t = row.clone();
            t.push(v);
            let r2 = ratio(&t, row_sum + v);
            if !row.is_empty() && r2 > best {
                break;
            }
            row.push(v);
            row_sum += v;
            best = r2;
            i += 1;
        }
        let thick = (row_sum * scale) / short;
        let mut pos = 0.0;
        for (k, v) in row.iter().enumerate() {
            let len = (v * scale) / thick;
            let idx = i - row.len() + k;
            out.push(if horiz {
                Box4 { i: idx, x, y: y + pos, w: thick, h: len }
            } else {
                Box4 { i: idx, x: x + pos, y, w: len, h: thick }
            });
            pos += len;
        }
        if horiz {
            x += thick;
            w -= thick;
        } else {
            y += thick;
            h -= thick;
        }
    }
    out
}

/// A node of the size tree: what `layout` and `largest` read.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub kind: String,
    pub bytes: f64,
    pub thing: bool,
    pub group: bool,
    pub children: Vec<Node>,
}
impl Node {
    pub fn new(name: &str, kind: &str, bytes: f64) -> Node {
        Node { name: name.into(), kind: kind.into(), bytes, thing: false, group: false, children: vec![] }
    }
}

/// `layout(tree, w, h)`: the children as boxes; those under 0.2% of the parent join one "Other (n)" box.
pub fn layout(tree: &Node, w: f64, h: f64) -> Vec<(Node, Box4)> {
    let total = tree.bytes;
    let mut kids = tree.children.clone();
    kids.sort_by(|a, b| b.bytes.total_cmp(&a.bytes));
    if kids.is_empty() || !(total > 0.0) {
        return vec![];
    }
    let small: Vec<Node> = kids.iter().filter(|c| c.bytes < total * 0.002).cloned().collect();
    if small.len() > 1 {
        kids.retain(|c| c.bytes >= total * 0.002);
        let mut g = Node::new(&format!("Other ({})", small.len()), "other", small.iter().map(|c| c.bytes).sum());
        g.group = true;
        g.children = small;
        kids.push(g);
        kids.sort_by(|a, b| b.bytes.total_cmp(&a.bytes));
    }
    let live: Vec<Node> = kids.into_iter().filter(|c| c.bytes > 0.0).collect();
    let vals: Vec<f64> = live.iter().map(|c| c.bytes).collect();
    squarify(&vals, 0.0, 0.0, w, h).into_iter().map(|b| (live[b.i].clone(), b)).collect()
}

/// `largest(tree, n)`: the n biggest things, biggest first (stable for equal sizes).
pub fn largest(tree: &Node, n: usize) -> Vec<Node> {
    fn walk(x: &Node, out: &mut Vec<Node>) {
        if x.thing {
            out.push(x.clone());
        } else {
            for c in &x.children {
                walk(c, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(tree, &mut out);
    out.sort_by(|a, b| b.bytes.total_cmp(&a.bytes));
    out.truncate(n);
    out
}
