//! drawing-anchors.js (0.12 ORS4.11 / ORS4.15, 0.17.0): what a dimension, a centre mark or a symbol on a drawing is attached to.
//! An anchor names a thing of the part by the NAMED faces both kernels keep (`regen.faces`, `regen.edges`), so it is found again
//! after the part is edited. Anchors, edges and faces are the JSON objects the JS holds (`{ k:'v', faces, p }` ...); the index of
//! a build, the candidates of a view and the hits of a pick are typed here and have `to_json` for the shapes the JS returns.

use crate::drawing_bolt_circle::{MAX_RING, on_one_circle};
use crate::js;
use crate::jv;
use crate::vec::{self as v, V3};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

type P2 = [f64; 2];

const KINDS: [&str; 13] = ["v", "m", "l", "c", "q", "on", "axis", "ring", "uv", "il", "sk", "fc", "fb"];

fn dist(a: V3, b: V3) -> f64 {
    v::len(v::sub(a, b))
}
fn r6(x: f64) -> f64 {
    js::round(x * 1e6) / 1e6
}
fn r3d(p: V3) -> Value {
    jv::nums(&[r6(p[0]), r6(p[1]), r6(p[2])])
}
fn num_of(o: &Value, k: &str) -> f64 {
    jv::n(o, k)
}
fn v3_of(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn p2_of(x: Option<&Value>) -> P2 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn get3(o: &Value, k: &str) -> V3 {
    v3_of(o.get(k))
}
fn has(o: &Value, k: &str) -> bool {
    o.get(k).is_some_and(|x| !x.is_null())
}
fn set3(o: &mut Value, k: &str, p: V3) {
    jv::set(o, k, jv::pt3(p));
}
fn names(a: &Value) -> Vec<String> {
    jv::arr(a.get("faces")).iter().map(|f| js::string_of(Some(f))).collect()
}
fn sorted_key(faces: &[String]) -> String {
    let mut f = faces.to_vec();
    f.sort_by(|a, b| js::cmp16(a, b));
    f.join("|")
}

/// `canon(d)`: a unit vector with a fixed sign.
pub fn canon(d: V3) -> V3 {
    let u = v::norm(d);
    let i = if u[0].abs() > 1e-9 {
        0
    } else if u[1].abs() > 1e-9 {
        1
    } else {
        2
    };
    if u[i] < 0.0 { v::mul(u, -1.0) } else { u }
}
/// `planeAxes(n)`: two unit vectors in the plane square to n, the same for the same n.
pub fn plane_axes(n: V3) -> (V3, V3) {
    let w = canon(n);
    let e1 = v::norm(v::cross(if w[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }, w));
    (e1, v::cross(w, e1))
}

/// Center, normal and radius of a circle.
#[derive(Clone, Copy, Debug)]
pub struct Circ {
    pub c: V3,
    pub n: V3,
    pub r: f64,
}

/// `circOf(e)`: center, normal and radius of a circular edge of either kernel.
pub fn circ_of(e: &Value) -> Option<Circ> {
    if jv::s(e, "type") != "circle" {
        return None;
    }
    if let Some(c) = e.get("circ").filter(|c| jv::truthy(Some(c))) {
        return Some(Circ { c: get3(c, "c"), n: get3(c, "n"), r: num_of(c, "r") });
    }
    let (a, b, at) = (get3(e, "a"), get3(e, "b"), get3(e, "at"));
    let full = dist(a, b) < 1e-9 * js::max(1.0, v::len(a));
    if full {
        return None;
    }
    let ab = v::sub(at, a);
    let ac = v::sub(b, a);
    let n = v::cross(ab, ac);
    let nn = v::dot(n, n);
    if nn < 1e-24 {
        return None;
    }
    let c = v::add(a, v::mul(v::add(v::mul(v::cross(n, ab), v::dot(ac, ac)), v::mul(v::cross(ac, n), v::dot(ab, ab))), 1.0 / (2.0 * nn)));
    Some(Circ { c, n: v::norm(n), r: dist(a, c) })
}
/// `isClosed(e)`.
pub fn is_closed(e: &Value) -> bool {
    dist(get3(e, "a"), get3(e, "b")) < 1e-6
}

/// A corner of the index.
#[derive(Clone, Debug)]
pub struct Vert {
    pub p: V3,
    pub faces: Vec<String>,
    pub key: String,
}

/// What anchors are found in: the part as built.
#[derive(Clone, Debug, Default)]
pub struct Index {
    pub edges: Vec<Value>,
    pub faces: Vec<Value>,
    by_key: HashMap<String, Vec<usize>>,
    pub verts: Vec<Vert>,
}

/// `anchorIndex(regen)`; regen = `{ edges, faces }`.
pub fn anchor_index(regen: Option<&Value>) -> Index {
    let edges: Vec<Value> = regen.map(|r| jv::arr(r.get("edges")).to_vec()).unwrap_or_default();
    let faces: Vec<Value> = regen.map(|r| jv::arr(r.get("faces")).to_vec()).unwrap_or_default();
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        by_key.entry(js::string_of(e.get("key"))).or_default().push(i);
    }
    struct Raw {
        p: V3,
        faces: Vec<String>,
    }
    const TOL: f64 = 2e-3;
    let mut cells: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut raw: Vec<Raw> = Vec::new();
    let cell = |p: V3| -> (i64, i64, i64) {
        let f = |x: f64| (x / (TOL * 4.0)).floor() as i64;
        (f(p[0]), f(p[1]), f(p[2]))
    };
    for e in &edges {
        if is_closed(e) {
            continue;
        }
        for p in [get3(e, "a"), get3(e, "b")] {
            let c = cell(p);
            let mut found: Option<usize> = None;
            'scan: for i in -1..=1 {
                for j in -1..=1 {
                    for k in -1..=1 {
                        if let Some(l) = cells.get(&(c.0 + i, c.1 + j, c.2 + k)) {
                            for &ix in l {
                                if dist(raw[ix].p, p) <= TOL {
                                    found = Some(ix);
                                    break 'scan;
                                }
                            }
                        }
                    }
                }
            }
            let ix = match found {
                Some(ix) => ix,
                None => {
                    raw.push(Raw { p, faces: Vec::new() });
                    cells.entry(c).or_default().push(raw.len() - 1);
                    raw.len() - 1
                }
            };
            for f in names(e) {
                if !raw[ix].faces.contains(&f) {
                    raw[ix].faces.push(f);
                }
            }
        }
    }
    let verts = raw
        .into_iter()
        .filter(|r| r.faces.len() >= 3 && !r.faces.iter().any(|f| f == "?"))
        .map(|r| {
            let mut f = r.faces;
            f.sort_by(|a, b| js::cmp16(a, b));
            let key = f.join("|");
            Vert { p: r.p, faces: f, key }
        })
        .collect();
    Index { edges, faces, by_key, verts }
}

fn nearest_by<'a, T>(list: impl IntoIterator<Item = &'a T>, p: V3, at: impl Fn(&T) -> V3) -> Option<&'a T>
where
    T: 'a,
{
    let mut best = None;
    let mut d = f64::INFINITY;
    for x in list {
        let q = dist(at(x), p);
        if q < d {
            d = q;
            best = Some(x);
        }
    }
    best
}

/// `edgeFor(ix, a, type, viewDir)`: the edge an anchor means.
fn edge_for<'a>(ix: &'a Index, a: &Value, want: Option<&str>, view_dir: Option<V3>) -> Option<&'a Value> {
    let key = sorted_key(&names(a));
    let list: Vec<&Value> = ix
        .by_key
        .get(&key)
        .map(|l| l.iter().map(|&i| &ix.edges[i]).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|e| match want {
            None => true,
            Some("circle") => circ_of(e).is_some(),
            Some(t) => jv::s(e, "type") == t,
        })
        .collect();
    let zi = jv::arr(a.get("zi"));
    if jv::truthy(a.get("zi"))
        && let Some(vd) = view_dir
    {
        let n1 = jv::as_num(zi.get(1)).unwrap_or(f64::NAN);
        if list.len() as f64 == n1 {
            let mut by: Vec<(&Value, f64)> = list.iter().map(|e| (*e, v::dot(get3(e, "at"), vd))).collect();
            // a stable sort by q.w - p.w
            let mut sorted: Vec<(&Value, f64)> = Vec::new();
            for it in by.drain(..) {
                let mut at = sorted.len();
                while at > 0 && it.1 - sorted[at - 1].1 > 0.0 {
                    at -= 1;
                }
                sorted.insert(at, it);
            }
            let i = jv::as_num(zi.first()).unwrap_or(f64::NAN);
            if let Some(idx) = js::idx(i)
                && let Some(pick) = sorted.get(idx)
                && sorted.iter().enumerate().all(|(k, q)| k == idx || (q.1 - pick.1).abs() > 1e-6)
            {
                return Some(pick.0);
            }
        }
    }
    nearest_by(list.iter(), get3(a, "p"), |e| get3(e, "at")).copied()
}

/// `axisExtent(ix, face, o, d)`: the extent of a round face along its axis → [t0, t1] from axis point o.
pub fn axis_extent(ix: &Index, face: &str, o: V3, d: V3) -> [f64; 2] {
    let (mut t0, mut t1) = (f64::INFINITY, f64::NEG_INFINITY);
    for e in &ix.edges {
        if !names(e).iter().any(|f| f == face) {
            continue;
        }
        let pts: Vec<V3> = match circ_of(e) {
            Some(c) => vec![c.c],
            None => vec![get3(e, "a"), get3(e, "b"), get3(e, "at")],
        };
        for p in pts {
            let k = v::dot(v::sub(p, o), d);
            t0 = js::min(t0, k);
            t1 = js::max(t1, k);
        }
    }
    if t1 >= t0 { [t0, t1] } else { [0.0, 0.0] }
}

/// `resolveAnchor(ix, a, viewDir)`: the anchor as the part is now (with `pt`), or none when what it named is gone.
pub fn resolve_anchor(ix: &Index, a: &Value, view_dir: Option<V3>) -> Option<Value> {
    let k = jv::s(a, "k");
    if k == "uv" {
        return Some(a.clone());
    }
    if k == "ring" {
        let mut holes = Vec::new();
        for h in jv::arr(a.get("holes")) {
            holes.push(resolve_anchor(ix, h, view_dir)?);
        }
        let q = ring_of(&holes)?;
        let mut out = a.clone();
        jv::set(&mut out, "holes", Value::Array(holes));
        set3(&mut out, "o", q.0);
        set3(&mut out, "n", q.1);
        jv::set(&mut out, "r", jv::num(q.2));
        set3(&mut out, "pt", q.0);
        return Some(out);
    }
    if k == "v" {
        let key = sorted_key(&names(a));
        let cands: Vec<&Vert> = ix.verts.iter().filter(|q| q.key == key).collect();
        let w = nearest_by(cands.iter(), get3(a, "p"), |q| q.p).copied()?;
        let mut out = a.clone();
        set3(&mut out, "p", w.p);
        set3(&mut out, "pt", w.p);
        return Some(out);
    }
    if k == "axis" {
        let face = jv::s(a, "face");
        let cands: Vec<&Value> = ix
            .faces
            .iter()
            .filter(|q| jv::s(q, "name") == face && matches!(jv::s(q, "type"), "cylinder" | "cone" | "thread") && jv::truthy(q.get("axis")))
            .collect();
        let f = nearest_by(cands.iter(), get3(a, "p"), |q| get3(q, "at")).copied()?;
        let ax = f.get("axis")?;
        let d = canon(get3(ax, "d"));
        let fo = get3(ax, "o");
        let o = v::sub(fo, v::mul(d, v::dot(fo, d)));
        let [t0, t1] = axis_extent(ix, face, o, d);
        let mut out = a.clone();
        set3(&mut out, "p", get3(f, "at"));
        set3(&mut out, "o", o);
        set3(&mut out, "d", d);
        let fr = f.get("r").filter(|x| !x.is_null()).or(a.get("r")).cloned().unwrap_or(Value::Null);
        jv::set(&mut out, "r", fr);
        jv::set(&mut out, "ends", Value::Array(vec![jv::pt3(v::add(o, v::mul(d, t0))), jv::pt3(v::add(o, v::mul(d, t1)))]));
        set3(&mut out, "pt", v::add(o, v::mul(d, (t0 + t1) / 2.0)));
        return Some(out);
    }
    let ang_set = a.get("ang").is_some();
    let want = match k {
        "l" => Some("line"),
        "c" | "q" => Some("circle"),
        "on" => Some(if ang_set { "circle" } else { "line" }),
        _ => None,
    };
    let e = edge_for(ix, a, want, view_dir)?;
    let at = get3(e, "at");
    let mut out = a.clone();
    if k == "m" {
        set3(&mut out, "p", at);
        set3(&mut out, "pt", at);
        return Some(out);
    }
    if k == "l" {
        set3(&mut out, "p", at);
        set3(&mut out, "a", get3(e, "a"));
        set3(&mut out, "b", get3(e, "b"));
        set3(&mut out, "pt", at);
        return Some(out);
    }
    if k == "on" && !ang_set {
        let (ea, eb) = (get3(e, "a"), get3(e, "b"));
        let d = canon(v::sub(eb, ea));
        let len = dist(ea, eb);
        let mid = v::mul(v::add(ea, eb), 0.5);
        let f = num_of(a, "f");
        set3(&mut out, "p", at);
        set3(&mut out, "pt", v::add(mid, v::mul(d, js::max(-0.5, js::min(0.5, f)) * len)));
        return Some(out);
    }
    let c = circ_of(e)?;
    set3(&mut out, "p", at);
    set3(&mut out, "o", c.c);
    set3(&mut out, "n", c.n);
    jv::set(&mut out, "r", jv::num(c.r));
    jv::set(&mut out, "closed", Value::Bool(is_closed(e)));
    if k == "c" {
        set3(&mut out, "pt", c.c);
    } else if k == "on" {
        let (e1, e2) = plane_axes(c.n);
        let ang = num_of(a, "ang");
        set3(&mut out, "pt", v::add(c.c, v::add(v::mul(e1, c.r * js::cos(ang)), v::mul(e2, c.r * js::sin(ang)))));
    } else {
        set3(&mut out, "pt", quadrant(&c, get3(a, "side"), view_dir));
    }
    Some(out)
}

/// `ringOf(holes)`: the circle through the centers of circle anchors → (o, n, r), or none when they are not on one.
pub fn ring_of(holes: &[Value]) -> Option<(V3, V3, f64)> {
    let first = holes.first()?;
    let n = canon(get3(first, "n"));
    let (e1, e2) = plane_axes(n);
    let o0 = get3(first, "o");
    let pts: Vec<P2> = holes
        .iter()
        .map(|h| {
            let q = v::sub(get3(h, "o"), o0);
            [v::dot(q, e1), v::dot(q, e2)]
        })
        .collect();
    for (i, h) in holes.iter().enumerate() {
        for g in holes.iter().skip(i + 1) {
            if dist(get3(g, "o"), get3(h, "o")) < 0.05 {
                return None;
            }
        }
    }
    if holes.iter().any(|h| v::dot(v::sub(get3(h, "o"), o0), n).abs() > 0.01) {
        return None;
    }
    let c = on_one_circle(&pts, crate::drawing_bolt_circle::RING_TOL)?;
    Some((v::add(o0, v::add(v::mul(e1, c.c[0]), v::mul(e2, c.c[1]))), n, c.r))
}

/// `quadrant(c, side, viewDir)`: the end of a circle seen edge-on, on the side `side`.
pub fn quadrant(c: &Circ, side: V3, view_dir: Option<V3>) -> V3 {
    let mut e = match view_dir {
        Some(d) => v::cross(c.n, d),
        None => side,
    };
    if v::len(e) < 1e-6 {
        e = side;
    }
    e = v::norm(e);
    if v::dot(e, side) < 0.0 {
        e = v::mul(e, -1.0);
    }
    v::add(c.c, v::mul(e, c.r))
}

/// `storedPoint(a, viewDir)`: the model point an anchor stands for from its stored numbers alone.
pub fn stored_point(a: &Value, view_dir: Option<V3>) -> V3 {
    let k = jv::s(a, "k");
    if k == "c" || k == "ring" {
        return get3(a, "o");
    }
    if k == "q" {
        return quadrant(&Circ { c: get3(a, "o"), n: get3(a, "n"), r: num_of(a, "r") }, get3(a, "side"), view_dir);
    }
    if k == "axis" {
        return match a.get("ends").filter(|e| jv::truthy(Some(e))) {
            Some(e) => {
                let ends = jv::arr(Some(e));
                v::mul(v::add(v3_of(ends.first()), v3_of(ends.get(1))), 0.5)
            }
            None => get3(a, "o"),
        };
    }
    if k == "on" && jv::truthy(a.get("last")) {
        return get3(a, "last");
    }
    get3(a, "p")
}

fn faces_of(a: &Value) -> Value {
    Value::Array(jv::arr(a.get("faces")).to_vec())
}
fn uv2(p: P2) -> Value {
    jv::pt2([r6(p[0]), r6(p[1])])
}

/// `stored(a)`: the anchor as the file keeps it.
pub fn stored(a: &Value) -> Value {
    let mut out = stored_base(a);
    if jv::truthy(a.get("zi")) && out.get("faces").is_some() {
        let z = jv::arr(a.get("zi"));
        jv::set(&mut out, "zi", Value::Array(vec![z.first().cloned().unwrap_or(Value::Null), z.get(1).cloned().unwrap_or(Value::Null)]));
    }
    out
}
fn stored_base(a: &Value) -> Value {
    let k = jv::s(a, "k");
    let m = |kk: &str| {
        let mut o = Map::new();
        o.insert("k".into(), kk.into());
        Value::Object(o)
    };
    let uv_list = |x: Option<&Value>| Value::Array(jv::arr(x).iter().map(|p| uv2(p2_of(Some(p)))).collect());
    match k {
        "uv" => {
            let mut o = m("uv");
            jv::set(&mut o, "uv", uv2(p2_of(a.get("uv"))));
            o
        }
        "il" => {
            let mut o = m("il");
            jv::set(&mut o, "uv", uv_list(a.get("uv")));
            if jv::truthy(a.get("item")) {
                jv::set(&mut o, "item", a["item"].clone());
                jv::set(&mut o, "seg", a.get("seg").cloned().unwrap_or(Value::Null));
            }
            o
        }
        "fc" => {
            let mut o = m("fc");
            jv::set(&mut o, "c", uv2(p2_of(a.get("c"))));
            jv::set(&mut o, "r", jv::num(r6(num_of(a, "r"))));
            if jv::truthy(a.get("arc")) {
                jv::set(&mut o, "arc", true.into());
            }
            o
        }
        "fb" => {
            let mut o = m("fb");
            jv::set(&mut o, "uv", uv_list(a.get("uv")));
            if jv::truthy(a.get("no")) {
                jv::set(&mut o, "no", a["no"].clone());
            }
            o
        }
        "sk" => {
            let mut o = m("sk");
            jv::set(&mut o, "item", a.get("item").cloned().unwrap_or(Value::Null));
            jv::set(&mut o, "i", a.get("i").cloned().unwrap_or(Value::Null));
            jv::set(&mut o, "uv", uv2(p2_of(a.get("uv"))));
            if num_of(a, "r") > 0.0 {
                jv::set(&mut o, "r", jv::num(r6(num_of(a, "r"))));
            }
            o
        }
        "v" | "m" | "l" | "c" | "q" | "on" => {
            let mut o = m(k);
            jv::set(&mut o, "faces", faces_of(a));
            jv::set(&mut o, "p", r3d(get3(a, "p")));
            match k {
                "l" => {
                    jv::set(&mut o, "a", r3d(get3(a, "a")));
                    jv::set(&mut o, "b", r3d(get3(a, "b")));
                }
                "c" | "q" => {
                    jv::set(&mut o, "o", r3d(get3(a, "o")));
                    jv::set(&mut o, "n", r3d(get3(a, "n")));
                    jv::set(&mut o, "r", jv::num(r6(num_of(a, "r"))));
                    if k == "q" {
                        jv::set(&mut o, "side", r3d(get3(a, "side")));
                    }
                }
                "on" => {
                    if a.get("ang").is_some() {
                        jv::set(&mut o, "ang", jv::num(r6(num_of(a, "ang"))));
                    } else {
                        jv::set(&mut o, "f", jv::num(r6(num_of(a, "f"))));
                    }
                    if jv::truthy(a.get("pt")) || jv::truthy(a.get("last")) {
                        let src = if jv::truthy(a.get("pt")) { "pt" } else { "last" };
                        jv::set(&mut o, "last", r3d(get3(a, src)));
                    }
                }
                _ => {}
            }
            o
        }
        "ring" => {
            let mut o = m("ring");
            jv::set(&mut o, "holes", Value::Array(jv::arr(a.get("holes")).iter().map(stored).collect()));
            jv::set(&mut o, "o", r3d(get3(a, "o")));
            jv::set(&mut o, "n", r3d(get3(a, "n")));
            jv::set(&mut o, "r", jv::num(r6(num_of(a, "r"))));
            o
        }
        _ => {
            let mut o = m("axis");
            jv::set(&mut o, "face", a.get("face").cloned().unwrap_or(Value::Null));
            jv::set(&mut o, "p", r3d(get3(a, "p")));
            jv::set(&mut o, "o", r3d(get3(a, "o")));
            jv::set(&mut o, "d", r3d(get3(a, "d")));
            jv::set(&mut o, "r", jv::num(r6(num_of(a, "r"))));
            if jv::truthy(a.get("ends")) {
                jv::set(&mut o, "ends", Value::Array(jv::arr(a.get("ends")).iter().map(|p| r3d(v3_of(Some(p)))).collect()));
            }
            o
        }
    }
}

fn finite(x: Option<&Value>) -> bool {
    x.and_then(|v| v.as_f64()).is_some_and(|n| n.is_finite() && n.abs() <= 1e9)
}
fn vecn(x: Option<&Value>, n: usize) -> bool {
    match x {
        Some(Value::Array(a)) => a.len() == n && a.iter().all(|e| finite(Some(e))),
        _ => false,
    }
}
fn name_ok(x: Option<&Value>) -> bool {
    match x {
        Some(Value::String(s)) => {
            let n = js::len16(s);
            n > 0 && n <= 300 && !s.chars().any(|c| c <= '\u{1f}')
        }
        _ => false,
    }
}
/// `/^a[1-9]\d{0,8}$/`
fn item_id(x: Option<&Value>) -> bool {
    match x.and_then(Value::as_str) {
        Some(s) => {
            let b = s.as_bytes();
            b.len() >= 2 && b.len() <= 10 && b[0] == b'a' && (b'1'..=b'9').contains(&b[1]) && b[2..].iter().all(u8::is_ascii_digit)
        }
        None => false,
    }
}
fn uv_pair(a: &Value) -> bool {
    let u = jv::arr(a.get("uv"));
    a.get("uv").is_some_and(Value::is_array) && u.len() == 2 && u.iter().all(|p| vecn(Some(p), 2)) && {
        let (p, q) = (p2_of(Some(&u[0])), p2_of(Some(&u[1])));
        js::hypot2(q[0] - p[0], q[1] - p[1]) > 1e-9
    }
}
fn int_in(x: Option<&Value>, lo: f64, hi: f64) -> bool {
    // Number.isInteger(x) && x >= lo && x < hi
    jv::int(x).is_some_and(|n| n >= lo && n < hi)
}
fn copy_of(a: &Value, key: &str) -> Value {
    a.get(key).cloned().unwrap_or(Value::Null)
}

/// `readAnchor(a)`: an anchor from an untrusted file → a clean copy, or none.
pub fn read_anchor(a: &Value) -> Option<Value> {
    let mut out = read_base(a)?;
    if out.get("faces").is_some()
        && let Some(z) = a.get("zi").and_then(Value::as_array)
        && z.len() == 2
        && z.iter().all(|e| jv::int(Some(e)).is_some_and(|n| n >= 0.0))
    {
        let (z0, z1) = (jv::n(&json!({"v": z[0]}), "v"), jv::n(&json!({"v": z[1]}), "v"));
        if z0 < z1 && z1 <= 1000.0 {
            jv::set(&mut out, "zi", Value::Array(vec![z[0].clone(), z[1].clone()]));
        }
    }
    Some(out)
}
fn read_base(a: &Value) -> Option<Value> {
    if !a.is_object() {
        return None;
    }
    let k = jv::s(a, "k");
    if !KINDS.contains(&k) || !a.get("k").is_some_and(Value::is_string) {
        return None;
    }
    let copy3 = |key: &str| Value::Array(jv::arr(a.get(key)).to_vec());
    let mk = |kk: &str| jv::obj(vec![("k", kk.into())]);
    match k {
        "uv" => {
            if vecn(a.get("uv"), 2) {
                let mut o = mk("uv");
                jv::set(&mut o, "uv", copy3("uv"));
                Some(o)
            } else {
                None
            }
        }
        "il" => {
            if !uv_pair(a) {
                return None;
            }
            let mut line = mk("il");
            jv::set(&mut line, "uv", Value::Array(jv::arr(a.get("uv")).to_vec()));
            if a.get("item").is_none() {
                return Some(line);
            }
            if item_id(a.get("item")) && int_in(a.get("seg"), 0.0, 10000.0) {
                jv::set(&mut line, "item", copy_of(a, "item"));
                jv::set(&mut line, "seg", copy_of(a, "seg"));
                Some(line)
            } else {
                None
            }
        }
        "fc" => {
            if vecn(a.get("c"), 2) && finite(a.get("r")) && num_of(a, "r") > 0.0 {
                let mut o = mk("fc");
                jv::set(&mut o, "c", copy3("c"));
                jv::set(&mut o, "r", copy_of(a, "r"));
                if jv::truthy(a.get("arc")) {
                    jv::set(&mut o, "arc", true.into());
                }
                Some(o)
            } else {
                None
            }
        }
        "fb" => {
            if !uv_pair(a) {
                return None;
            }
            if a.get("no").is_some() && !int_in(a.get("no"), 1.0, 100000.0) {
                return None;
            }
            let mut o = mk("fb");
            jv::set(&mut o, "uv", Value::Array(jv::arr(a.get("uv")).to_vec()));
            if a.get("no").is_some() {
                jv::set(&mut o, "no", copy_of(a, "no"));
            }
            Some(o)
        }
        "sk" => {
            if !item_id(a.get("item")) || !int_in(a.get("i"), 0.0, 11000.0) || !vecn(a.get("uv"), 2) {
                return None;
            }
            if a.get("r").is_some() && !(finite(a.get("r")) && num_of(a, "r") > 0.0) {
                return None;
            }
            let mut o = mk("sk");
            jv::set(&mut o, "item", copy_of(a, "item"));
            jv::set(&mut o, "i", copy_of(a, "i"));
            jv::set(&mut o, "uv", copy3("uv"));
            if a.get("r").is_some() {
                jv::set(&mut o, "r", copy_of(a, "r"));
            }
            Some(o)
        }
        "ring" => {
            let holes_in = a.get("holes").and_then(Value::as_array)?;
            if holes_in.len() < 3
                || holes_in.len() > MAX_RING
                || !vecn(a.get("o"), 3)
                || !vecn(a.get("n"), 3)
                || !finite(a.get("r"))
                || num_of(a, "r") <= 0.0
            {
                return None;
            }
            let mut holes = Vec::new();
            for h in holes_in {
                if jv::s(h, "k") == "c" {
                    holes.push(read_anchor(h)?);
                } else {
                    return None;
                }
            }
            let mut o = mk("ring");
            jv::set(&mut o, "holes", Value::Array(holes));
            jv::set(&mut o, "o", copy3("o"));
            jv::set(&mut o, "n", copy3("n"));
            jv::set(&mut o, "r", copy_of(a, "r"));
            Some(o)
        }
        "axis" => {
            if !name_ok(a.get("face")) || !vecn(a.get("p"), 3) || !vecn(a.get("o"), 3) || !vecn(a.get("d"), 3) || !finite(a.get("r")) {
                return None;
            }
            if a.get("ends").is_some() {
                let e = a.get("ends").and_then(Value::as_array);
                if !e.is_some_and(|e| e.len() == 2 && e.iter().all(|q| vecn(Some(q), 3))) {
                    return None;
                }
            }
            let mut o = mk("axis");
            jv::set(&mut o, "face", copy_of(a, "face"));
            jv::set(&mut o, "p", copy3("p"));
            jv::set(&mut o, "o", copy3("o"));
            jv::set(&mut o, "d", copy3("d"));
            jv::set(&mut o, "r", copy_of(a, "r"));
            if jv::truthy(a.get("ends")) {
                jv::set(
                    &mut o,
                    "ends",
                    Value::Array(jv::arr(a.get("ends")).iter().map(|q| Value::Array(jv::arr(Some(q)).to_vec())).collect()),
                );
            }
            Some(o)
        }
        _ => {
            let n = a.get("faces").and_then(Value::as_array).map_or(0, Vec::len);
            let count_ok = if k == "v" { (3..=40).contains(&n) } else { n == 2 };
            if !count_ok || !jv::arr(a.get("faces")).iter().all(|f| name_ok(Some(f))) || !vecn(a.get("p"), 3) {
                return None;
            }
            let mut o = mk(k);
            jv::set(&mut o, "faces", Value::Array(jv::arr(a.get("faces")).to_vec()));
            jv::set(&mut o, "p", copy3("p"));
            if k == "l" {
                if !vecn(a.get("a"), 3) || !vecn(a.get("b"), 3) {
                    return None;
                }
                jv::set(&mut o, "a", copy3("a"));
                jv::set(&mut o, "b", copy3("b"));
            }
            if k == "c" || k == "q" {
                if !vecn(a.get("o"), 3) || !vecn(a.get("n"), 3) || !finite(a.get("r")) || num_of(a, "r") <= 0.0 {
                    return None;
                }
                jv::set(&mut o, "o", copy3("o"));
                jv::set(&mut o, "n", copy3("n"));
                jv::set(&mut o, "r", copy_of(a, "r"));
            }
            if k == "q" {
                if !vecn(a.get("side"), 3) {
                    return None;
                }
                jv::set(&mut o, "side", copy3("side"));
            }
            if k == "on" {
                if finite(a.get("ang")) {
                    jv::set(&mut o, "ang", copy_of(a, "ang"));
                } else if finite(a.get("f")) {
                    jv::set(&mut o, "f", copy_of(a, "f"));
                } else {
                    return None;
                }
                if vecn(a.get("last"), 3) {
                    jv::set(&mut o, "last", copy3("last"));
                }
            }
            Some(o)
        }
    }
}

// ---------------------------------------------------------------- what can be clicked in a view

/// A view's basis `{ right, up, dir }`.
#[derive(Clone, Copy, Debug)]
pub struct Basis {
    pub right: V3,
    pub up: V3,
    pub dir: V3,
}
fn uv_of(b: &Basis, p: V3) -> P2 {
    [v::dot(p, b.right), v::dot(p, b.up)]
}

/// A clickable point of a view.
#[derive(Clone, Debug)]
pub struct CandPoint {
    pub uv: P2,
    pub w: f64,
    pub rank: f64,
    pub anchor: Value,
    pub p3: V3,
}
/// A clickable curve of a view.
#[derive(Clone, Debug)]
pub struct CandCurve {
    pub pts: Vec<P2>,
    pub p3: Vec<V3>,
    pub w: f64,
    pub kind: String,
    pub anchor: Value,
    pub face: Option<bool>,
    pub closed: Option<bool>,
    pub r: Option<f64>,
    pub ends: Option<Vec<Value>>,
    pub circ: Option<Circ>,
}
/// A clickable axis of a view.
#[derive(Clone, Debug)]
pub struct CandAxis {
    pub pts: [P2; 2],
    pub anchor: Value,
}
/// `viewCandidates` answer.
#[derive(Clone, Debug, Default)]
pub struct Candidates {
    pub points: Vec<CandPoint>,
    pub curves: Vec<CandCurve>,
    pub axes: Vec<CandAxis>,
    pub dir: Option<V3>,
}

fn pts_json(p: &[P2]) -> Value {
    Value::Array(p.iter().map(|q| jv::pt2(*q)).collect())
}
fn circ_json(c: &Circ) -> Value {
    jv::obj(vec![("c", jv::pt3(c.c)), ("n", jv::pt3(c.n)), ("r", jv::num(c.r))])
}
impl Candidates {
    /// The object the JS returns.
    pub fn to_json(&self) -> Value {
        let points: Vec<Value> = self
            .points
            .iter()
            .map(|p| {
                jv::obj(vec![
                    ("uv", jv::pt2(p.uv)),
                    ("w", jv::num(p.w)),
                    ("rank", jv::num(p.rank)),
                    ("anchor", p.anchor.clone()),
                    ("p3", jv::pt3(p.p3)),
                ])
            })
            .collect();
        let curves: Vec<Value> = self
            .curves
            .iter()
            .map(|c| {
                let mut o = jv::obj(vec![
                    ("pts", pts_json(&c.pts)),
                    ("p3", Value::Array(c.p3.iter().map(|p| jv::pt3(*p)).collect())),
                    ("w", jv::num(c.w)),
                    ("type", c.kind.as_str().into()),
                    ("anchor", c.anchor.clone()),
                ]);
                if let Some(f) = c.face {
                    jv::set(&mut o, "face", f.into());
                }
                if let Some(f) = c.closed {
                    jv::set(&mut o, "closed", f.into());
                }
                if let Some(r) = c.r {
                    jv::set(&mut o, "r", jv::num(r));
                }
                if let Some(e) = &c.ends {
                    jv::set(&mut o, "ends", Value::Array(e.clone()));
                }
                if let Some(ci) = &c.circ {
                    jv::set(&mut o, "circ", circ_json(ci));
                }
                o
            })
            .collect();
        let axes: Vec<Value> = self.axes.iter().map(|a| jv::obj(vec![("pts", pts_json(&a.pts)), ("anchor", a.anchor.clone())])).collect();
        let mut o = jv::obj(vec![("points", Value::Array(points)), ("curves", Value::Array(curves)), ("axes", Value::Array(axes))]);
        if let Some(d) = self.dir {
            jv::set(&mut o, "dir", jv::pt3(d));
        }
        o
    }
}

/// `circlePoly(e, c, n)`.
pub fn circle_poly(e: &Value, c: &Circ, n: usize) -> Vec<V3> {
    let e1 = v::norm(v::sub(get3(e, "a"), c.c));
    let e2 = v::norm(v::cross(c.n, e1));
    let mut sweep = 2.0 * std::f64::consts::PI;
    if !is_closed(e) {
        let angle = |p: V3| {
            let q = v::sub(p, c.c);
            let a = js::atan2(v::dot(q, e2), v::dot(q, e1));
            if a < 0.0 { a + 2.0 * std::f64::consts::PI } else { a }
        };
        let am = angle(get3(e, "at"));
        let ab = angle(get3(e, "b"));
        sweep = if am <= ab { ab } else { ab - 2.0 * std::f64::consts::PI };
    }
    (0..=n)
        .map(|i| {
            let a = sweep * (i as f64) / (n as f64);
            v::add(c.c, v::add(v::mul(e1, c.r * js::cos(a)), v::mul(e2, c.r * js::sin(a))))
        })
        .collect()
}
fn on_arc(e: &Value, c: &Circ, p: V3) -> bool {
    circle_poly(e, c, 180).iter().any(|q| dist(*q, p) <= c.r * 0.02 + 1e-6)
}

/// `viewCandidates(ix, basis, { cutAt })`: everything of the part that can be taken hold of in a view.
pub fn view_candidates(ix: &Index, basis: &Basis, cut_at: Option<f64>) -> Candidates {
    let mut points: Vec<CandPoint> = Vec::new();
    let mut curves: Vec<CandCurve> = Vec::new();
    let mut axes: Vec<CandAxis> = Vec::new();
    let w = |p: V3| v::dot(p, basis.dir);
    let gone = |p: V3| cut_at.is_some_and(|c| w(p) > c + 1e-4);
    let mut add = |points: &mut Vec<CandPoint>, p: V3, anchor: Value, rank: f64| {
        if !gone(p) {
            points.push(CandPoint { uv: uv_of(basis, p), w: w(p), rank, anchor, p3: p });
        }
    };
    for vx in &ix.verts {
        add(&mut points, vx.p, json!({"k": "v", "faces": vx.faces, "p": jv::pt3(vx.p)}), 0.0);
    }
    for e in &ix.edges {
        let fl = names(e);
        if fl.iter().any(|f| f == "?") {
            continue;
        }
        let faces = Value::Array(jv::arr(e.get("faces")).to_vec());
        let at = get3(e, "at");
        if let Some(c) = circ_of(e) {
            let facing = v::dot(v::norm(c.n), basis.dir).abs();
            let anchor = jv::obj(vec![
                ("k", "c".into()),
                ("faces", faces.clone()),
                ("p", jv::pt3(at)),
                ("o", jv::pt3(c.c)),
                ("n", jv::pt3(c.n)),
                ("r", jv::num(c.r)),
            ]);
            add(&mut points, c.c, anchor.clone(), 1.0);
            if facing < 1e-4 {
                let ends: Vec<Value> = [1.0, -1.0]
                    .iter()
                    .map(|s| {
                        let side = v::mul(v::norm(v::cross(c.n, basis.dir)), *s);
                        jv::obj(vec![
                            ("k", "q".into()),
                            ("faces", faces.clone()),
                            ("p", jv::pt3(at)),
                            ("o", jv::pt3(c.c)),
                            ("n", jv::pt3(c.n)),
                            ("r", jv::num(c.r)),
                            ("side", jv::pt3(side)),
                        ])
                    })
                    .collect();
                let pts: Vec<V3> = ends.iter().map(|q| quadrant(&c, get3(q, "side"), Some(basis.dir))).collect();
                let closed = is_closed(e);
                for (i, q) in ends.iter().enumerate() {
                    if closed || on_arc(e, &c, pts[i]) {
                        add(&mut points, pts[i], q.clone(), 1.0);
                    }
                }
                if !gone(c.c) && closed {
                    curves.push(CandCurve {
                        pts: pts.iter().map(|p| uv_of(basis, *p)).collect(),
                        p3: pts.clone(),
                        w: w(c.c),
                        kind: "edgeon".into(),
                        anchor: anchor.clone(),
                        face: None,
                        closed: None,
                        r: None,
                        ends: Some(ends.clone()),
                        circ: Some(c),
                    });
                }
            } else if !gone(c.c) {
                let poly = circle_poly(e, &c, 72);
                curves.push(CandCurve {
                    pts: poly.iter().map(|p| uv_of(basis, *p)).collect(),
                    p3: poly,
                    w: w(c.c),
                    kind: "circle".into(),
                    anchor: anchor.clone(),
                    face: Some(facing > 1.0 - 1e-6),
                    closed: Some(is_closed(e)),
                    r: Some(c.r),
                    ends: None,
                    circ: None,
                });
            }
            if !is_closed(e) {
                add(&mut points, at, json!({"k": "m", "faces": faces, "p": jv::pt3(at)}), 3.0);
            }
            continue;
        }
        if jv::s(e, "type") != "line" {
            continue;
        }
        add(&mut points, at, json!({"k": "m", "faces": faces.clone(), "p": jv::pt3(at)}), 2.0);
        let (ea, eb) = (get3(e, "a"), get3(e, "b"));
        if gone(ea) && gone(eb) {
            continue;
        }
        let pa = uv_of(basis, ea);
        let pb = uv_of(basis, eb);
        if js::hypot2(pb[0] - pa[0], pb[1] - pa[1]) > 1e-6 {
            curves.push(CandCurve {
                pts: vec![pa, pb],
                p3: vec![ea, eb],
                w: js::max(w(ea), w(eb)),
                kind: "line".into(),
                anchor: json!({"k": "l", "faces": faces, "p": jv::pt3(at), "a": jv::pt3(ea), "b": jv::pt3(eb)}),
                face: None,
                closed: None,
                r: None,
                ends: None,
                circ: None,
            });
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for f in &ix.faces {
        let name = jv::s(f, "name");
        let ty = jv::s(f, "type");
        if name.is_empty() || !jv::truthy(f.get("axis")) || (ty != "cylinder" && ty != "cone") || seen.iter().any(|s| s == name) {
            continue;
        }
        let ax = &f["axis"];
        if v::dot(v::norm(get3(ax, "d")), basis.dir).abs() > 1e-4 {
            continue;
        }
        seen.push(name.to_string());
        let r = if jv::truthy(f.get("r")) { f["r"].clone() } else { json!(1) };
        let probe = jv::obj(vec![
            ("k", "axis".into()),
            ("face", name.into()),
            ("p", f.get("at").cloned().unwrap_or(Value::Null)),
            ("o", ax.get("o").cloned().unwrap_or(Value::Null)),
            ("d", ax.get("d").cloned().unwrap_or(Value::Null)),
            ("r", r),
        ]);
        if let Some(q) = resolve_anchor(ix, &probe, None)
            && !gone(get3(&q, "pt"))
        {
            let ends = jv::arr(q.get("ends"));
            axes.push(CandAxis { pts: [uv_of(basis, v3_of(ends.first())), uv_of(basis, v3_of(ends.get(1)))], anchor: q });
        }
    }
    Candidates { points, curves, axes, dir: Some(basis.dir) }
}

/// A segment's nearest point.
#[derive(Clone, Copy, Debug)]
pub struct SegDist {
    pub d: f64,
    pub q: P2,
    pub k: f64,
}
/// `segDist(p, a, b)`.
pub fn seg_dist(p: P2, a: P2, b: P2) -> SegDist {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let l = dx * dx + dy * dy;
    let k = if l > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l)) } else { 0.0 };
    SegDist { d: js::hypot2(p[0] - a[0] - dx * k, p[1] - a[1] - dy * k), q: [a[0] + dx * k, a[1] + dy * k], k }
}

/// `anchorKey(a)`: two hits with the same words are one thing.
pub fn anchor_key(a: &Value) -> String {
    let q = |x: Option<&Value>| match x {
        Some(Value::Array(l)) => {
            l.iter().map(|n| js::num_str(js::round(jv::as_num(Some(n)).unwrap_or(f64::NAN) * 1e4) / 1e4)).collect::<Vec<_>>().join(",")
        }
        _ => String::new(),
    };
    if jv::s(a, "k") == "axis" {
        return format!("axis|{}|{}", jv::s(a, "face"), q(a.get("p")));
    }
    let side = if jv::s(a, "k") == "q" { format!("|{}", q(a.get("side"))) } else { String::new() };
    format!("{}|{}|{}{}", jv::s(a, "k"), sorted_key(&names(a)), q(a.get("p")), side)
}

/// One hit of a pick.
#[derive(Clone, Debug)]
pub struct Hit {
    pub kind: String,
    pub anchor: Value,
    pub uv: P2,
    pub d: f64,
    pub w: f64,
    pub rank: f64,
    pub closed: Option<bool>,
    pub face: Option<bool>,
    pub edge_on: Option<bool>,
    pub pts: Option<Vec<P2>>,
    pub ends: Option<Vec<Value>>,
    pub p3: Option<Vec<V3>>,
    pub at3: Option<V3>,
    pub near3: Vec<V3>,
    pub depth_at: Option<f64>,
    pub carried: bool,
    pub hidden: Option<bool>,
    pub key: Option<String>,
}
impl Hit {
    fn new(kind: &str, anchor: Value, uv: P2) -> Hit {
        Hit {
            kind: kind.into(),
            anchor,
            uv,
            d: f64::NAN,
            w: f64::NAN,
            rank: f64::NAN,
            closed: None,
            face: None,
            edge_on: None,
            pts: None,
            ends: None,
            p3: None,
            at3: None,
            near3: Vec::new(),
            depth_at: None,
            carried: false,
            hidden: None,
            key: None,
        }
    }
    /// The object the JS returns (undefined fields left out).
    pub fn to_json(&self) -> Value {
        let mut o = jv::obj(vec![("type", self.kind.as_str().into()), ("anchor", self.anchor.clone()), ("uv", jv::pt2(self.uv))]);
        if let Some(c) = self.closed {
            jv::set(&mut o, "closed", c.into());
        }
        if let Some(c) = self.face {
            jv::set(&mut o, "face", c.into());
        }
        if let Some(c) = self.edge_on {
            jv::set(&mut o, "edgeOn", c.into());
        }
        if let Some(p) = &self.pts {
            jv::set(&mut o, "pts", pts_json(p));
        }
        if let Some(e) = &self.ends {
            jv::set(&mut o, "ends", Value::Array(e.clone()));
        }
        if let Some(p) = &self.p3 {
            jv::set(&mut o, "p3", Value::Array(p.iter().map(|q| jv::pt3(*q)).collect()));
        }
        if let Some(p) = self.at3 {
            jv::set(&mut o, "at3", jv::pt3(p));
        }
        if self.kind == "line" || self.kind == "circle" {
            jv::set(&mut o, "near3", Value::Array(self.near3.iter().map(|q| jv::pt3(*q)).collect()));
        }
        if self.carried {
            jv::set(&mut o, "carried", true.into());
        }
        if self.kind != "line" || !self.carried {
            jv::set(&mut o, "d", jv::num(self.d));
            jv::set(&mut o, "w", jv::num(self.w));
            jv::set(&mut o, "rank", jv::num(self.rank));
        }
        if let Some(k) = &self.key {
            jv::set(&mut o, "key", k.as_str().into());
        }
        if let Some(h) = self.hidden {
            jv::set(&mut o, "hidden", h.into());
        }
        if let Some(d) = self.depth_at {
            jv::set(&mut o, "depthAt", jv::num(d));
        }
        o
    }
}

fn at_on(c: &CandCurve, i: usize, k: f64) -> V3 {
    v::add(c.p3[i], v::mul(v::sub(c.p3[i + 1], c.p3[i]), k))
}

fn hits_of(cand: &Candidates, uv: P2, tol: f64, kind: &str, list: &mut Vec<Hit>) {
    let mut take = |mut h: Hit, d: f64, w: f64, rank: f64| {
        if d <= tol {
            h.d = d;
            h.w = w;
            h.rank = rank;
            list.push(h);
        }
    };
    if kind == "point" {
        for p in &cand.points {
            let mut h = Hit::new("point", p.anchor.clone(), p.uv);
            h.at3 = Some(p.p3);
            take(h, js::hypot2(p.uv[0] - uv[0], p.uv[1] - uv[1]), p.w, p.rank);
        }
    }
    if kind == "line" || kind == "circle" {
        for c in &cand.curves {
            if if kind == "line" { c.kind != "line" } else { c.kind == "line" } {
                continue;
            }
            let dir = cand.dir.unwrap_or([0.0, 0.0, 0.0]);
            for i in 0..c.pts.len().saturating_sub(1) {
                let s = seg_dist(uv, c.pts[i], c.pts[i + 1]);
                let at = at_on(c, i, s.k);
                let mut h = Hit::new(if c.kind == "line" { "line" } else { "circle" }, c.anchor.clone(), s.q);
                h.closed = c.closed;
                h.face = c.face;
                h.edge_on = Some(c.kind == "edgeon");
                h.pts = Some(c.pts.clone());
                h.ends = c.ends.clone();
                h.p3 = Some(c.p3.clone());
                h.at3 = Some(at);
                h.near3 = if c.kind == "circle" {
                    let o = get3(&c.anchor, "o");
                    [0.99, 1.01].iter().map(|f| v::add(o, v::mul(v::sub(at, o), *f))).collect()
                } else {
                    Vec::new()
                };
                h.depth_at = Some(v::dot(at, dir));
                let rank = if c.kind == "circle" && c.face == Some(true) { 0.0 } else { 1.0 };
                take(h, s.d, c.w, rank);
            }
        }
    }
    if kind == "axis" {
        for a in &cand.axes {
            let s = seg_dist(uv, a.pts[0], a.pts[1]);
            let mid = [(a.pts[0][0] + a.pts[1][0]) / 2.0, (a.pts[0][1] + a.pts[1][1]) / 2.0];
            let len0 = js::hypot2(a.pts[1][0] - a.pts[0][0], a.pts[1][1] - a.pts[0][1]);
            let len = if len0 == 0.0 || len0.is_nan() { 1.0 } else { len0 };
            let across = ((uv[0] - mid[0]) * (a.pts[1][1] - a.pts[0][1]) - (uv[1] - mid[1]) * (a.pts[1][0] - a.pts[0][0])).abs() / len;
            let along = ((uv[0] - mid[0]) * (a.pts[1][0] - a.pts[0][0]) + (uv[1] - mid[1]) * (a.pts[1][1] - a.pts[0][1])).abs() / len;
            let d = if along <= len / 2.0 + tol && across <= num_of(&a.anchor, "r") + tol { js::min(s.d, tol) } else { s.d };
            let mut h = Hit::new("axis", a.anchor.clone(), s.q);
            h.pts = Some(a.pts.to_vec());
            take(h, d, 0.0, 0.0);
        }
    }
}

/// `bestOf(hits, tol)`: the closest; within 5 percent of the tolerance rank decides, then depth.
fn best_of<'a>(hits: impl IntoIterator<Item = &'a Hit>, tol: f64) -> Option<&'a Hit> {
    let mut best: Option<&Hit> = None;
    for h in hits {
        let take = match best {
            None => true,
            Some(b) => {
                h.d < b.d - tol * 0.05 || ((h.d - b.d).abs() <= tol * 0.05 && (h.rank < b.rank || (h.rank == b.rank && h.w > b.w + 1e-6)))
            }
        };
        if take {
            best = Some(h);
        }
    }
    best
}

/// `pickAnchors(cand, uv, tol, want, covered)`: ALL the different model things under a view point, of the first kind in
/// `want` that has any, in the order `pickAnchor` takes them.
pub fn pick_anchors(cand: &Candidates, uv: P2, tol: f64, want: &[&str], covered: Option<&dyn Fn(V3) -> bool>) -> Vec<Hit> {
    for kind in want {
        let mut hits = Vec::new();
        hits_of(cand, uv, tol, kind, &mut hits);
        if hits.is_empty() {
            continue;
        }
        let mut by: Vec<(String, Vec<Hit>)> = Vec::new();
        for h in hits {
            let key = anchor_key(&h.anchor);
            match by.iter_mut().find(|(k, _)| *k == key) {
                Some((_, l)) => l.push(h),
                None => by.push((key, vec![h])),
            }
        }
        let mut left: Vec<Hit> = Vec::new();
        for (key, l) in by {
            if let Some(b) = best_of(l.iter(), tol) {
                let mut b = b.clone();
                b.key = Some(key);
                left.push(b);
            }
        }
        let mut out = Vec::new();
        while !left.is_empty() {
            let Some(bi) = best_index(&left, tol) else { break };
            let mut b = left.remove(bi);
            let hidden = covered.is_some_and(|cv| b.at3.is_some_and(|p| cv(p) || b.near3.iter().any(|q| cv(*q))));
            b.hidden = Some(hidden);
            if b.depth_at.is_none() {
                b.depth_at = Some(b.w);
            }
            out.push(b);
        }
        return out;
    }
    Vec::new()
}
fn best_index(hits: &[Hit], tol: f64) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, h) in hits.iter().enumerate() {
        let take = match best {
            None => true,
            Some(bi) => {
                let b = &hits[bi];
                h.d < b.d - tol * 0.05 || ((h.d - b.d).abs() <= tol * 0.05 && (h.rank < b.rank || (h.rank == b.rank && h.w > b.w + 1e-6)))
            }
        };
        if take {
            best = Some(i);
        }
    }
    best
}

/// `pickAnchor(cand, uv, tol, want)`.
pub fn pick_anchor(cand: &Candidates, uv: P2, tol: f64, want: &[&str]) -> Option<Hit> {
    pick_anchors(cand, uv, tol, want, None).into_iter().next()
}

/// `pickCarried(cand, uv, tol, limit)`: a click in empty space in line with a straight edge, past its end.
pub fn pick_carried(cand: &Candidates, uv: P2, tol: f64, limit: f64) -> Option<Hit> {
    struct Best {
        across: f64,
        past: f64,
        hit: Hit,
    }
    let mut best: Option<Best> = None;
    for c in &cand.curves {
        if c.kind != "line" {
            continue;
        }
        let (a, b) = (c.pts[0], c.pts[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = js::hypot2(dx, dy);
        if !(l > 1e-9) {
            continue;
        }
        let along = ((uv[0] - a[0]) * dx + (uv[1] - a[1]) * dy) / l;
        let across = ((uv[0] - a[0]) * dy - (uv[1] - a[1]) * dx).abs() / l;
        if across > tol {
            continue;
        }
        let past = if along < 0.0 {
            -along
        } else if along > l {
            along - l
        } else {
            0.0
        };
        if past <= 0.0 || past > limit {
            continue;
        }
        let end = if along < 0.0 { a } else { b };
        let better = match &best {
            None => true,
            Some(bs) => across < bs.across - tol * 0.05 || ((across - bs.across).abs() <= tol * 0.05 && past < bs.past),
        };
        if better {
            let mut h = Hit::new("line", c.anchor.clone(), end);
            h.edge_on = Some(false);
            h.pts = Some(c.pts.clone());
            h.carried = true;
            best = Some(Best { across, past, hit: h });
        }
    }
    best.map(|b| b.hit)
}

/// `onEdge(hit)`: the anchor for a point along a picked edge.
pub fn on_edge(hit: &Hit) -> Option<Value> {
    if hit.kind != "line" {
        return None;
    }
    let e = &hit.anchor;
    let (ea, eb) = (get3(e, "a"), get3(e, "b"));
    let d = canon(v::sub(eb, ea));
    let mid = v::mul(v::add(ea, eb), 0.5);
    let pts = hit.pts.as_ref()?;
    let (pa, pb) = (pts[0], pts[1]);
    let dx = pb[0] - pa[0];
    let dy = pb[1] - pa[1];
    let l = dx * dx + dy * dy;
    let k = if l > 0.0 { ((hit.uv[0] - pa[0]) * dx + (hit.uv[1] - pa[1]) * dy) / l } else { 0.5 };
    let p3 = v::add(ea, v::mul(v::sub(eb, ea), k));
    let len = v::len(v::sub(eb, ea));
    Some(jv::obj(vec![
        ("k", "on".into()),
        ("faces", faces_of(e)),
        ("p", e.get("p").cloned().unwrap_or(Value::Null)),
        ("f", jv::num(v::dot(v::sub(p3, mid), d) / len)),
        ("last", jv::pt3(p3)),
    ]))
}

/// `onCircle(anchor, basis, uv)`: the point of a circle seen face-on nearest view point uv, as an 'on' anchor.
pub fn on_circle(anchor: &Value, basis: &Basis, uv: P2) -> Option<Value> {
    let n = get3(anchor, "n");
    let (e1, e2) = plane_axes(n);
    let o = get3(anchor, "o");
    let c = uv_of(basis, o);
    let a1 = uv_of(basis, e1);
    let a2 = uv_of(basis, e2);
    let d = [uv[0] - c[0], uv[1] - c[1]];
    let det = a1[0] * a2[1] - a1[1] * a2[0];
    if det.abs() < 1e-9 {
        return None;
    }
    let x = (d[0] * a2[1] - d[1] * a2[0]) / det;
    let y = (a1[0] * d[1] - a1[1] * d[0]) / det;
    let ang = js::atan2(y, x);
    let r = num_of(anchor, "r");
    let last = v::add(o, v::add(v::mul(e1, r * js::cos(ang)), v::mul(e2, r * js::sin(ang))));
    Some(jv::obj(vec![
        ("k", "on".into()),
        ("faces", faces_of(anchor)),
        ("p", anchor.get("p").cloned().unwrap_or(Value::Null)),
        ("ang", jv::num(ang)),
        ("last", jv::pt3(last)),
    ]))
}

/// `uvHolds(segs, uv, tol)`: the lines a view draws, for 'uv' anchors.
pub fn uv_holds(segs: &[[f64; 4]], uv: P2, tol: f64) -> bool {
    segs.iter().any(|g| seg_dist(uv, [g[0], g[1]], [g[2], g[3]]).d <= tol)
}

/// `itemSides(q)`: the straight sides of a line, polyline or rectangle drawn on a view.
pub fn item_sides(q: Option<&Value>) -> Vec<[P2; 2]> {
    let Some(q) = q else { return Vec::new() };
    if jv::s(q, "kind") != "sketch" || !jv::truthy(q.get("view")) || jv::s(q, "shape") == "circle" {
        return Vec::new();
    }
    let pts: Vec<P2> = jv::arr(q.get("pts")).iter().map(|p| p2_of(Some(p))).collect();
    if jv::s(q, "shape") == "rect" {
        if pts.len() < 2 {
            return Vec::new();
        }
        let (a, b) = (pts[0], pts[1]);
        let c = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]];
        return (0..4).map(|i| [c[i], c[(i + 1) % 4]]).collect();
    }
    let mut out: Vec<[P2; 2]> = Vec::new();
    for i in 1..pts.len() {
        out.push([pts[i - 1], pts[i]]);
    }
    if jv::truthy(q.get("closed")) && pts.len() > 2 {
        out.push([pts[pts.len() - 1], pts[0]]);
    }
    out
}

/// One point of a drawn shape.
#[derive(Clone, Copy, Debug)]
pub struct ItemPoint {
    pub i: usize,
    pub uv: P2,
    pub r: Option<f64>,
}
/// `itemPoints(q)`: the points of a shape drawn on a view that a dimension can take hold of.
pub fn item_points(q: Option<&Value>) -> Vec<ItemPoint> {
    let Some(q) = q else { return Vec::new() };
    if jv::s(q, "kind") != "sketch" || !jv::truthy(q.get("view")) || !q.get("pts").is_some_and(Value::is_array) {
        return Vec::new();
    }
    let pts: Vec<P2> = jv::arr(q.get("pts")).iter().map(|p| p2_of(Some(p))).collect();
    if jv::s(q, "shape") == "circle" {
        let r = if pts.len() > 1 { js::hypot2(pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]) } else { 0.0 };
        return if r > 1e-9 { vec![ItemPoint { i: 0, uv: pts[0], r: Some(r) }] } else { Vec::new() };
    }
    let corners: Vec<P2> = if jv::s(q, "shape") == "rect" {
        if pts.len() > 1 {
            vec![[pts[0][0], pts[0][1]], [pts[1][0], pts[0][1]], [pts[1][0], pts[1][1]], [pts[0][0], pts[1][1]]]
        } else {
            Vec::new()
        }
    } else {
        pts
    };
    let mut out: Vec<ItemPoint> = corners.iter().enumerate().map(|(i, p)| ItemPoint { i, uv: [p[0], p[1]], r: None }).collect();
    for (j, [a, b]) in item_sides(Some(q)).iter().enumerate() {
        out.push(ItemPoint { i: 1000 + j, uv: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], r: None });
    }
    out
}
/// `itemPoint(q, i)`.
pub fn item_point(q: Option<&Value>, i: usize) -> Option<ItemPoint> {
    item_points(q).into_iter().find(|p| p.i == i)
}

/// The answer of `drawnLineAt`: an 'il' anchor and the point on it.
#[derive(Clone, Debug)]
pub struct DrawnLine {
    pub anchor: Value,
    pub near: P2,
}
/// `drawnLineAt(items, viewId, segs, uv, tol, minLen)`.
pub fn drawn_line_at(items: &[Value], view_id: &str, segs: &[[f64; 4]], uv: P2, tol: f64, min_len: f64) -> Option<DrawnLine> {
    let mut best: Option<DrawnLine> = None;
    let mut d = tol;
    for q in items {
        if jv::s(q, "view") != view_id {
            continue;
        }
        for (seg, [a, b]) in item_sides(Some(q)).into_iter().enumerate() {
            let s = seg_dist(uv, a, b);
            if s.d <= d {
                d = s.d;
                best = Some(DrawnLine {
                    anchor: jv::obj(vec![
                        ("k", "il".into()),
                        ("uv", Value::Array(vec![jv::pt2(a), jv::pt2(b)])),
                        ("item", q.get("id").cloned().unwrap_or(Value::Null)),
                        ("seg", jv::unum(seg)),
                    ]),
                    near: s.q,
                });
            }
        }
    }
    if best.is_some() {
        return best;
    }
    for (gi, g) in segs.iter().enumerate() {
        let a = [g[0], g[1]];
        let b = [g[2], g[3]];
        let len = js::hypot2(b[0] - a[0], b[1] - a[1]);
        if len <= js::max(min_len, 1e-9) {
            continue;
        }
        let s = seg_dist(uv, a, b);
        if s.d > d {
            continue;
        }
        let bends = segs.iter().enumerate().any(|(hi, h)| {
            if hi == gi {
                return false;
            }
            let c = [h[0], h[1]];
            let e = [h[2], h[3]];
            let l2 = js::hypot2(e[0] - c[0], e[1] - c[1]);
            if l2 <= 1e-9 || ![c, e].iter().any(|p| [a, b].iter().any(|q| js::hypot2(p[0] - q[0], p[1] - q[1]) <= 1e-6)) {
                return false;
            }
            let turn = ((b[0] - a[0]) * (e[1] - c[1]) - (b[1] - a[1]) * (e[0] - c[0])).abs() / (len * l2);
            turn > 0.009 && turn < 0.42 && l2 < len * 3.0
        });
        if !bends {
            d = s.d;
            best = Some(DrawnLine {
                anchor: jv::obj(vec![("k", "il".into()), ("uv", Value::Array(vec![jv::pt2(a), jv::pt2(b)]))]),
                near: s.q,
            });
        }
    }
    best
}

/// `snapUv(segs, uv, tol)`: snap a view point to a drawn segment's end (else onto a segment).
pub fn snap_uv(segs: &[[f64; 4]], uv: P2, tol: f64) -> Option<P2> {
    let (mut end, mut on): (Option<P2>, Option<P2>) = (None, None);
    let (mut de, mut dd) = (tol, tol);
    for g in segs {
        for q in [[g[0], g[1]], [g[2], g[3]]] {
            let d = js::hypot2(q[0] - uv[0], q[1] - uv[1]);
            if d <= de {
                de = d;
                end = Some(q);
            }
        }
        let s = seg_dist(uv, [g[0], g[1]], [g[2], g[3]]);
        if s.d <= dd {
            dd = s.d;
            on = Some(s.q);
        }
    }
    end.or(on)
}

// ---------------------------------------------------------------- MW.1109: a flat pattern view's own circles, arcs and bend lines

/// A circle or arc of a flat pattern.
#[derive(Clone, Debug)]
pub struct FlatCircle {
    pub c: P2,
    pub r: f64,
    pub arc: bool,
    pub a0: f64,
    pub a1: f64,
}
/// A straight bend line of a flat pattern.
#[derive(Clone, Debug)]
pub struct FlatBend {
    pub a: P2,
    pub b: P2,
    pub no: Option<Value>,
}
/// What a flat pattern holds that dimensions can take.
#[derive(Clone, Debug, Default)]
pub struct FlatParts {
    pub circles: Vec<FlatCircle>,
    pub bends: Vec<FlatBend>,
    pub corners: Vec<P2>,
}
impl FlatParts {
    /// The object the JS returns.
    pub fn to_json(&self) -> Value {
        let circles: Vec<Value> = self
            .circles
            .iter()
            .map(|g| {
                let mut o = jv::obj(vec![("c", jv::pt2(g.c)), ("r", jv::num(g.r))]);
                if g.arc {
                    jv::set(&mut o, "arc", true.into());
                    jv::set(&mut o, "a0", jv::num(g.a0));
                    jv::set(&mut o, "a1", jv::num(g.a1));
                }
                o
            })
            .collect();
        let bends: Vec<Value> = self
            .bends
            .iter()
            .map(|b| {
                let mut o = jv::obj(vec![("a", jv::pt2(b.a)), ("b", jv::pt2(b.b))]);
                if let Some(n) = &b.no {
                    jv::set(&mut o, "no", n.clone());
                }
                o
            })
            .collect();
        jv::obj(vec![
            ("circles", Value::Array(circles)),
            ("bends", Value::Array(bends)),
            ("corners", Value::Array(self.corners.iter().map(|p| jv::pt2(*p)).collect())),
        ])
    }
}
/// `flatPartsOf(fl)`.
pub fn flat_parts_of(fl: Option<&Value>) -> FlatParts {
    let mut out = FlatParts::default();
    let Some(fl) = fl else { return out };
    let arc_end = |c: P2, r: f64, deg: f64| {
        [c[0] + r * js::cos(deg * std::f64::consts::PI / 180.0), c[1] + r * js::sin(deg * std::f64::consts::PI / 180.0)]
    };
    for g in jv::arr(fl.get("segs")) {
        match jv::s(g, "type") {
            "line" => {
                out.corners.push(p2_of(g.get("a")));
                out.corners.push(p2_of(g.get("b")));
            }
            "poly" => {
                for p in jv::arr(g.get("pts")) {
                    out.corners.push(p2_of(Some(p)));
                }
            }
            "circle" => out.circles.push(FlatCircle { c: p2_of(g.get("c")), r: num_of(g, "r"), arc: false, a0: f64::NAN, a1: f64::NAN }),
            "arc" => {
                let (c, r, a0, a1) = (p2_of(g.get("c")), num_of(g, "r"), num_of(g, "a0"), num_of(g, "a1"));
                out.circles.push(FlatCircle { c, r, arc: true, a0, a1 });
                out.corners.push(arc_end(c, r, a0));
                out.corners.push(arc_end(c, r, a1));
            }
            _ => {}
        }
    }
    for s in jv::arr(fl.get("slits")) {
        out.corners.push(p2_of(s.get("a")));
        out.corners.push(p2_of(s.get("b")));
    }
    for b in jv::arr(fl.get("bends")) {
        if !jv::truthy(b.get("arc")) && jv::truthy(b.get("a")) && jv::truthy(b.get("b")) {
            out.bends.push(FlatBend {
                a: p2_of(b.get("a")),
                b: p2_of(b.get("b")),
                no: if jv::truthy(b.get("no")) { b.get("no").cloned() } else { None },
            });
        }
    }
    out
}
fn on_sweep(g: &FlatCircle, p: P2) -> bool {
    if !g.arc {
        return true;
    }
    let m360 = |x: f64| ((x % 360.0) + 360.0) % 360.0;
    let a = m360(js::atan2(p[1] - g.c[1], p[0] - g.c[0]) * 180.0 / std::f64::consts::PI);
    let s = m360(g.a1 - g.a0);
    let sw = if s == 0.0 || s.is_nan() { 360.0 } else { s };
    m360(a - g.a0) <= sw + 1e-6
}
/// `fcFind(parts, a)`: the circle or arc of the flat pattern an 'fc' anchor stands for.
pub fn fc_find<'a>(parts: &'a FlatParts, a: &Value) -> Option<&'a FlatCircle> {
    let c = p2_of(a.get("c"));
    let want_arc = jv::truthy(a.get("arc"));
    parts
        .circles
        .iter()
        .find(|g| g.arc == want_arc && js::hypot2(g.c[0] - c[0], g.c[1] - c[1]) <= 0.01 && (g.r - num_of(a, "r")).abs() <= 0.01)
}
/// `fbFind(parts, a)`: the straight bend an 'fb' anchor stands for.
pub fn fb_find<'a>(parts: &'a FlatParts, a: &Value) -> Option<&'a FlatBend> {
    let same = |p: P2, q: P2| js::hypot2(p[0] - q[0], p[1] - q[1]) <= 0.01;
    let uv = jv::arr(a.get("uv"));
    let (u0, u1) = (p2_of(uv.first()), p2_of(uv.get(1)));
    if let Some(b) = parts.bends.iter().find(|b| (same(b.a, u0) && same(b.b, u1)) || (same(b.a, u1) && same(b.b, u0))) {
        return Some(b);
    }
    if jv::truthy(a.get("no")) {
        return parts.bends.iter().find(|b| jv::strict_eq(b.no.as_ref(), a.get("no")));
    }
    None
}

/// `pickFlat(parts, segs, items, viewId, uv, tol, want)`.
pub fn pick_flat(parts: &FlatParts, segs: &[[f64; 4]], items: &[Value], view_id: &str, uv: P2, tol: f64, want: &[&str]) -> Option<Value> {
    let r4 = |x: f64| js::round(x * 1e4) / 1e4;
    let r6x = |x: f64| js::round(x * 1e6) / 1e6;
    for kind in want {
        if *kind == "point" {
            let mut best: Option<P2> = None;
            let mut d = tol;
            for p in &parts.corners {
                let e = js::hypot2(p[0] - uv[0], p[1] - uv[1]);
                if e <= d {
                    d = e;
                    best = Some(*p);
                }
            }
            if best.is_none() && !want.contains(&"line") && !want.contains(&"circle") {
                best = snap_uv(segs, uv, tol);
            }
            if let Some(b) = best {
                return Some(jv::obj(vec![
                    ("type", "point".into()),
                    ("anchor", jv::obj(vec![("k", "uv".into()), ("uv", jv::pt2([r4(b[0]), r4(b[1])]))])),
                    ("uv", jv::pt2(b)),
                    ("free", true.into()),
                ]));
            }
        }
        if *kind == "circle" {
            let mut best: Option<Value> = None;
            let mut d = f64::INFINITY;
            for g in &parts.circles {
                let dc = js::hypot2(uv[0] - g.c[0], uv[1] - g.c[1]);
                if !on_sweep(g, uv) {
                    continue;
                }
                let mut e = (dc - g.r).abs();
                if !g.arc && dc < g.r && g.r <= 4.0 * tol {
                    e = js::min(e, tol * 0.5);
                }
                if e <= tol && e < d {
                    d = e;
                    let a = js::atan2(uv[1] - g.c[1], uv[0] - g.c[0]);
                    let mut anchor =
                        jv::obj(vec![("k", "fc".into()), ("c", jv::pt2([r6x(g.c[0]), r6x(g.c[1])])), ("r", jv::num(r6x(g.r)))]);
                    if g.arc {
                        jv::set(&mut anchor, "arc", true.into());
                    }
                    best = Some(jv::obj(vec![
                        ("type", "circle".into()),
                        ("anchor", anchor),
                        ("uv", jv::pt2([g.c[0] + g.r * js::cos(a), g.c[1] + g.r * js::sin(a)])),
                        ("closed", (!g.arc).into()),
                        ("face", true.into()),
                    ]));
                }
            }
            if best.is_some() {
                return best;
            }
        }
        if *kind == "line" {
            let mut best: Option<Value> = None;
            let mut d = tol;
            for b in &parts.bends {
                let s = seg_dist(uv, b.a, b.b);
                if s.d <= d {
                    d = s.d;
                    let mut anchor = jv::obj(vec![("k", "fb".into()), ("uv", Value::Array(vec![jv::pt2(b.a), jv::pt2(b.b)]))]);
                    if let Some(n) = &b.no {
                        jv::set(&mut anchor, "no", n.clone());
                    }
                    best = Some(jv::obj(vec![
                        ("type", "line".into()),
                        ("anchor", anchor),
                        ("uv", jv::pt2(s.q)),
                        ("pts", Value::Array(vec![jv::pt2(b.a), jv::pt2(b.b)])),
                    ]));
                }
            }
            if let Some(edge) = drawn_line_at(items, view_id, segs, uv, d, 0.0) {
                let euv = jv::arr(edge.anchor.get("uv"));
                let s = if euv.len() == 2 { Some(seg_dist(uv, p2_of(euv.first()), p2_of(euv.get(1)))) } else { None };
                if best.is_none() || s.is_some_and(|s| s.d < d - 1e-9) {
                    let mut o = jv::obj(vec![
                        ("type", "line".into()),
                        ("anchor", edge.anchor.clone()),
                        ("uv", jv::pt2(edge.near)),
                        ("pts", edge.anchor.get("uv").cloned().unwrap_or(Value::Null)),
                    ]);
                    if jv::truthy(edge.anchor.get("item")) {
                        jv::set(&mut o, "drawn", true.into());
                    }
                    best = Some(o);
                }
            }
            if best.is_some() {
                return best;
            }
        }
    }
    None
}
