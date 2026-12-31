//! measure.js (0.17.0) and diameter.js: what the 0.16-level `measure.rs` lacks. A flat face's outline (`boundaryOf`, `loopLength`),
//! the facts of a picked face (`faceInfo`, with the revolution face's radius where it was clicked and the `curved` mark of
//! `facetStrip`), the angles of a line to the axes, the true length of an arc edge, the box round some of a mesh (`boundsOf`,
//! `ON_PLATE`), round things (`roundOf`, `roundPair`, `mainOf`), and the words of a length, area or volume in the part's units
//! (`words`, `wordsOf`: millimeters, inches, fractions, feet and inches, centimeters, meters, a unit of one's own, decimal places,
//! `both` systems) with the rows built on them: `quickWords`, `plateRow`, `plateWords`, `stabilityRows`. Builds and picks are the
//! JS objects as JSON, as in `measure.rs`.
//!
//! Spec gaps: `faceInfo` of a revolution face whose `surf` record `surfaces::read_surface` refuses keeps the face's own
//! radius (the JS computes with the unchecked record); the sort of `boundaryOf` is stable on equal areas.

use crate::drawing_units::{self as du, FigureOpts, Own, Units};
use crate::i18n::{F, t as tr};
use crate::js;
use crate::jv;
use crate::measure::{BuildM, seg_seg};
use crate::surfaces;
use crate::vec::{self as v, M4, V3};
use serde_json::Value;
use std::collections::HashMap;

const IDENT: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `DIAMETER`.
pub const DIAMETER: &str = "Ø";

/// `diameterText(value, gap)`: the sign before the value.
pub fn diameter_text(value: &str, gap: &str) -> String {
    format!("{DIAMETER}{gap}{value}")
}

/// `stripDiameter(text)`: what was typed into a diameter box without a sign: "Ø12" and "⌀12" are read as "12"
/// (`/^(\s*=?\s*)[Ø⌀ø]\s*/` → `$1`).
pub fn strip_diameter(text: &str) -> String {
    let a: Vec<char> = text.chars().collect();
    let ws = |i: usize| a.get(i).is_some_and(|c| js::is_ws(*c));
    let mut i = 0;
    while ws(i) {
        i += 1;
    }
    if a.get(i) == Some(&'=') {
        i += 1;
    }
    while ws(i) {
        i += 1;
    }
    if !a.get(i).is_some_and(|c| matches!(c, 'Ø' | '⌀' | 'ø')) {
        return text.to_string();
    }
    let mut k = i + 1;
    while ws(k) {
        k += 1;
    }
    a[..i].iter().chain(a[k..].iter()).collect()
}

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn m4(x: Option<&Value>) -> M4 {
    match x.filter(|m| jv::truthy(Some(m))) {
        None => IDENT,
        Some(m) => {
            let a = jv::arr(Some(m));
            let mut out = [f64::NAN; 16];
            for (i, o) in out.iter_mut().enumerate() {
                *o = jv::as_num(a.get(i)).unwrap_or(f64::NAN);
            }
            out
        }
    }
}
fn w(m: &M4, p: V3) -> V3 {
    v::apply_mat(m, p)
}
fn wd(m: &M4, d: V3) -> V3 {
    v::norm(v::apply_dir(m, d))
}
fn pt(b: &BuildM, i: usize) -> V3 {
    let g = |k: usize| i.checked_mul(3).and_then(|x| x.checked_add(k)).and_then(|j| b.positions.get(j)).copied().unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn corner(b: &BuildM, i: usize) -> usize {
    b.indices.get(i).map_or(usize::MAX, |&x| x as usize)
}
fn tri_pts(b: &BuildM, t: usize) -> [V3; 3] {
    let base = t.saturating_mul(3);
    [pt(b, corner(b, base)), pt(b, corner(b, base.saturating_add(1))), pt(b, corner(b, base.saturating_add(2)))]
}
fn deg(r: f64) -> f64 {
    r * 180.0 / std::f64::consts::PI
}
fn acos_c(x: f64) -> f64 {
    js::acos(js::max(-1.0, js::min(1.0, x)))
}

/// `exactEdges(build)`: OpenCascade, or Exact Solids whose measure is exact: the edge table holds true lengths.
pub fn exact_edges(build: &Value) -> bool {
    jv::truthy(build.get("exact")) || build.get("krn").is_some_and(|k| jv::truthy(Some(k)) && jv::is_str(k.get("method"), "exact"))
}

/// `isPointPick(pick)`: a vertex, midpoint, centre, point or arc pick (the `measure.rs` `is_point_kind` has no arc: the JS set does).
pub fn is_point_pick(kind: &str) -> bool {
    matches!(kind, "vertex" | "midpoint" | "center" | "point" | "arc")
}

/// `axisAngles(d)`: the angles of a line to the X, Y and Z axes, 0 to 90 degrees each.
pub fn axis_angles(d: V3) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        *o = deg(js::atan2(js::hypot2(d[(k + 1) % 3], d[(k + 2) % 3]), d[k].abs()));
    }
    out
}

/// `trueArc(e, full)`: the length of a circle edge that carries its circle (`circ { c, n, r }`): the sweep from `a` to `b` through `at`.
pub fn true_arc(e: &Value, full: bool) -> f64 {
    let circ = e.get("circ");
    let (c, n, r) = (p3(circ.and_then(|x| x.get("c"))), p3(circ.and_then(|x| x.get("n"))), jv::n(circ.unwrap_or(&Value::Null), "r"));
    let tau = 2.0 * std::f64::consts::PI;
    if full {
        return tau * r;
    }
    let (a, b, at) = (p3(e.get("a")), p3(e.get("b")), p3(e.get("at")));
    let u = v::sub(a, c);
    let vv = v::cross(v::norm(n), u);
    let turn = |p: V3| {
        let d = v::sub(p, c);
        let t = js::atan2(v::dot(vv, d), v::dot(u, d));
        if t < 0.0 { t + tau } else { t }
    };
    let end = turn(b);
    r * (if turn(at) <= end { end } else { tau - end })
}

/// `faceTris(build, pick)`: mesh triangles of a picked face: exact face index or mesh planar group.
pub fn face_tris(b: &BuildM, pick: &Value) -> Vec<usize> {
    let mut out = Vec::new();
    if !b.has_mesh {
        return out;
    }
    let index = jv::as_num(pick.get("index"));
    if let (Some(ix), Some(tf)) = (index.filter(|x| *x >= 0.0), &b.tri_face) {
        for (t, f) in tf.iter().enumerate() {
            if *f == ix {
                out.push(t);
            }
        }
    } else if let Some(ts) = pick.get("tris").filter(|x| jv::truthy(Some(x))) {
        out.extend(jv::arr(Some(ts)).iter().filter_map(|x| x.as_u64().and_then(|n| usize::try_from(n).ok())));
    }
    out
}

fn tri_vec(b: &BuildM, t: usize) -> V3 {
    let [a, bb, c] = tri_pts(b, t);
    v::cross(v::sub(bb, a), v::sub(c, a))
}

/// `facetStrip(build, tris)` (0.16 MW.1252): is this face one strip of a curved wall read as facets (an imported mesh)? At least two
/// neighbours that turn a little (0.5 to 31 degrees) and are about as large as the face itself.
pub fn facet_strip(b: &BuildM, tris: &[usize]) -> bool {
    let Some(tf) = &b.tri_face else { return false };
    if tris.is_empty() || tris.len() > 8 || tf.len() > 100_000 {
        return false;
    }
    let nt = b.indices.len() / 3;
    let key = |vi: usize| {
        let g =
            |k: usize| js::num_str(js::round(b.positions.get(vi.saturating_mul(3).saturating_add(k)).copied().unwrap_or(f64::NAN) * 1e4));
        format!("{},{},{}", g(0), g(1), g(2))
    };
    let side = |t: usize, k: usize| {
        let (p, q) = (key(corner(b, t * 3 + k)), key(corner(b, t * 3 + (k + 1) % 3)));
        if p <= q { format!("{p}|{q}") } else { format!("{q}|{p}") }
    };
    let mine: std::collections::HashSet<usize> = tris.iter().copied().collect();
    let mut sides: HashMap<String, V3> = HashMap::new();
    for &t in tris {
        for k in 0..3 {
            sides.insert(side(t, k), tri_vec(b, t));
        }
    }
    let area = |list: &[usize]| list.iter().fold(0.0, |s, &t| s + v::len(tri_vec(b, t)) / 2.0);
    let own = area(tris);
    let mut seen: std::collections::HashSet<u64> = std::collections::HashSet::new();
    for t in 0..nt {
        if mine.contains(&t) {
            continue;
        }
        for k in 0..3 {
            let Some(n) = sides.get(&side(t, k)).copied() else { continue };
            let bend = deg(acos_c(v::dot(v::norm(n), v::norm(tri_vec(b, t)))));
            let fk = tf.get(t).copied().unwrap_or(f64::NAN).to_bits();
            if bend < 0.5 || bend > 31.0 || seen.contains(&fk) {
                continue;
            }
            let all: Vec<usize> =
                (0..nt).filter(|q| tf.get(*q).copied().unwrap_or(f64::NAN) == tf.get(t).copied().unwrap_or(f64::NAN)).collect();
            let r = area(&all) / own;
            if r > 0.5 && r < 2.0 {
                seen.insert(fk);
            }
        }
        if seen.len() >= 2 {
            return true;
        }
    }
    false
}

/// An insertion-ordered counting map with `Map` semantics (a deleted key set again goes to the end).
#[derive(Default)]
struct Open {
    items: Vec<Option<((usize, usize), usize)>>,
    at: HashMap<(usize, usize), usize>,
}
impl Open {
    fn get(&self, k: (usize, usize)) -> usize {
        self.at.get(&k).and_then(|i| self.items.get(*i)).and_then(|x| x.as_ref()).map_or(0, |x| x.1)
    }
    fn set(&mut self, k: (usize, usize), n: usize) {
        if let Some(i) = self.at.get(&k).copied() {
            if let Some(Some(slot)) = self.items.get_mut(i) {
                slot.1 = n;
                return;
            }
        }
        self.at.insert(k, self.items.len());
        self.items.push(Some((k, n)));
    }
    fn delete(&mut self, k: (usize, usize)) {
        if let Some(i) = self.at.remove(&k) {
            if let Some(slot) = self.items.get_mut(i) {
                *slot = None;
            }
        }
    }
    fn clear(&mut self) {
        self.items.clear();
        self.at.clear();
    }
    fn put(&mut self, a: usize, b: usize) {
        if a == b {
            return;
        }
        let back = (b, a);
        let n = self.get(back);
        if n > 0 {
            if n == 1 {
                self.delete(back);
            } else {
                self.set(back, n - 1);
            }
            return;
        }
        let k = (a, b);
        let c = self.get(k);
        self.set(k, c + 1);
    }
    fn edges(&self) -> Vec<(usize, usize)> {
        self.items.iter().flatten().flat_map(|(k, n)| std::iter::repeat_n(*k, *n)).collect()
    }
}

/// One loop's length: the exact edges under it where the build has them, else the walk round the facets. → (length, approximate).
fn loop_length(b: &BuildM, exact: bool, pts: &[V3], size: f64) -> (f64, bool) {
    let n = pts.len();
    let mut walk = 0.0;
    let mut curved = false;
    for i in 0..n {
        let (a, bb, c) = (pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        let (u, vv) = (v::sub(bb, a), v::sub(c, bb));
        walk += v::len(u);
        let bend = js::atan2(v::len(v::cross(u, vv)), v::dot(u, vv)) * 180.0 / std::f64::consts::PI;
        if bend > 0.05 && bend < 31.0 {
            curved = true;
        }
    }
    if let (true, Some(segs), Some(se)) = (exact, &b.edge_segs, &b.seg_edge)
        && !b.edges.is_empty()
    {
        let mut used: Vec<usize> = Vec::new();
        let tol = 1e-3 * size;
        let mut all = true;
        let mut i = 0;
        while i < n && all {
            let mid = v::mul(v::add(pts[i], pts[(i + 1) % n]), 0.5);
            let (mut best, mut bd) = (-1.0f64, tol);
            for (k, e) in se.iter().enumerate() {
                if *e < 0.0 {
                    continue;
                }
                let g = |j: usize| segs.get(k.saturating_mul(6).saturating_add(j)).copied().unwrap_or(f64::NAN);
                let (s, en) = ([g(0), g(1), g(2)], [g(3), g(4), g(5)]);
                let d = v::len(v::sub(mid, seg_seg(&[mid, mid], &[s, en])[1]));
                if d < bd {
                    bd = d;
                    best = *e;
                    if d < 1e-6 * size {
                        break;
                    }
                }
            }
            if best < 0.0 {
                all = false;
            } else {
                let bi = js::usize_of(js::i64_of(best));
                if !used.contains(&bi) {
                    used.push(bi);
                }
            }
            i += 1;
        }
        if all {
            let len = used.iter().fold(0.0, |s, i| s + b.edges.get(*i).map_or(f64::NAN, |e| jv::n(e, "len")));
            return (len, false);
        }
    }
    (walk, curved)
}

/// `boundaryOf(build, tris)` (0.15 MW.736): the lengths round a flat face's facets → `{ outer, inner: [lengths, shortest first],
/// approximate, outerApprox, innerApprox }`, or none. The boundary edges of the triangles (those with no partner the other way) are
/// walked into loops; the loop enclosing the most area is the outer one.
pub fn boundary_of(build: &Value, tris: &[usize]) -> Option<Value> {
    let b = BuildM::from_json(build);
    boundary_of_in(&b, exact_edges(build), tris)
}

fn boundary_of_in(b: &BuildM, exact: bool, tris: &[usize]) -> Option<Value> {
    if !b.has_mesh || tris.is_empty() || tris.len() > 200_000 {
        return None;
    }
    let mut size = 1e-9;
    for &t in tris {
        for p in tri_pts(b, t) {
            size = js::max(size, js::max(p[0].abs(), js::max(p[1].abs(), p[2].abs())));
        }
    }
    let q = 1e-5 * size;
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut at: Vec<V3> = Vec::new();
    let mut id_of = |p: V3| -> usize {
        let k = [js::round(p[0] / q), js::round(p[1] / q), js::round(p[2] / q)];
        for a in [-1.0, 0.0, 1.0] {
            for bb in [-1.0, 0.0, 1.0] {
                for c in [-1.0, 0.0, 1.0] {
                    let key = format!("{},{},{}", js::num_str(k[0] + a), js::num_str(k[1] + bb), js::num_str(k[2] + c));
                    if let Some(i) = ids.get(&key).copied()
                        && v::len(v::sub(at.get(i).copied().unwrap_or([f64::NAN; 3]), p)) <= q
                    {
                        return i;
                    }
                }
            }
        }
        ids.insert(format!("{},{},{}", js::num_str(k[0]), js::num_str(k[1]), js::num_str(k[2])), at.len());
        at.push(p);
        at.len() - 1
    };
    let mut open = Open::default();
    for &t in tris {
        let vs: Vec<usize> = tri_pts(b, t).iter().map(|p| id_of(*p)).collect();
        open.put(vs[0], vs[1]);
        open.put(vs[1], vs[2]);
        open.put(vs[2], vs[0]);
    }
    let mut edges = open.edges();
    let mut verts: Vec<usize> = Vec::new();
    for (a, c) in &edges {
        for x in [a, c] {
            if !verts.contains(x) {
                verts.push(*x);
            }
        }
    }
    let atp = |i: usize| at.get(i).copied().unwrap_or([f64::NAN; 3]);
    if edges.len().saturating_mul(verts.len()) <= 4_000_000 {
        open.clear();
        for &(a, c) in &edges {
            let d = v::sub(atp(c), atp(a));
            let l2 = v::dot(d, d);
            let mut mid: Vec<(f64, usize)> = Vec::new();
            for &vx in &verts {
                if vx == a || vx == c {
                    continue;
                }
                let s = v::dot(v::sub(atp(vx), atp(a)), d) / l2;
                if s > 1e-9 && s < 1.0 - 1e-9 && v::len(v::sub(atp(vx), v::add(atp(a), v::mul(d, s)))) <= q {
                    mid.push((s, vx));
                }
            }
            mid.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut way = vec![a];
            way.extend(mid.iter().map(|x| x.1));
            way.push(c);
            for i in 1..way.len() {
                open.put(way[i - 1], way[i]);
            }
        }
        edges = open.edges();
    }
    let mut from: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut from_at: HashMap<usize, usize> = HashMap::new();
    for &(a, c) in &edges {
        let i = *from_at.entry(a).or_insert_with(|| {
            from.push((a, Vec::new()));
            from.len() - 1
        });
        from[i].1.push(c);
    }
    let mut loops: Vec<Vec<V3>> = Vec::new();
    for ki in 0..from.len() {
        let start = from[ki].0;
        while !from[ki].1.is_empty() {
            let mut way = vec![start];
            let mut vx = from[ki].1.pop().unwrap_or(start);
            loop {
                let next_has = from_at.get(&vx).is_some_and(|i| !from[*i].1.is_empty());
                if vx == start || !next_has || way.len() > edges.len() {
                    break;
                }
                way.push(vx);
                let i = from_at.get(&vx).copied().unwrap_or(0);
                vx = from[i].1.pop().unwrap_or(start);
            }
            if vx == start && way.len() > 2 {
                loops.push(way.iter().map(|i| atp(*i)).collect());
            }
        }
    }
    if loops.is_empty() {
        return None;
    }
    let area_of = |pts: &[V3]| {
        let mut s = [0.0; 3];
        for (i, p) in pts.iter().enumerate() {
            s = v::add(s, v::cross(v::sub(*p, pts[0]), v::sub(pts[(i + 1) % pts.len()], pts[0])));
        }
        v::len(s) / 2.0
    };
    let mut out: Vec<(f64, f64, bool)> = loops
        .iter()
        .map(|pts| {
            let (len, approx) = loop_length(b, exact, pts, size);
            (area_of(pts), len, approx)
        })
        .collect();
    out.sort_by(|a, c| c.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut holes: Vec<(f64, f64, bool)> = out.iter().skip(1).copied().collect();
    holes.sort_by(|a, c| a.1.partial_cmp(&c.1).unwrap_or(std::cmp::Ordering::Equal));
    let first = out.first().copied()?;
    Some(jv::obj(vec![
        ("outer", jv::num(first.1)),
        ("inner", Value::Array(holes.iter().map(|h| jv::num(h.1)).collect())),
        ("approximate", out.iter().any(|l| l.2).into()),
        ("outerApprox", first.2.into()),
        ("innerApprox", Value::Array(holes.iter().map(|h| h.2.into()).collect())),
    ]))
}

/// `faceInfo(build, pick)`: the facts of a picked face (also what stands under a free spot on it).
pub fn face_info(build: &Value, pick: &Value) -> Value {
    let b = BuildM::from_json(build);
    let m = m4(pick.get("matrix"));
    let mut out = jv::obj(vec![("kind", "face".into()), ("exact", b.exact.into())]);
    let ix = jv::as_num(pick.get("index"));
    let face = ix
        .filter(|x| *x >= 0.0 && js::is_integer(*x))
        .and_then(|x| b.faces.get(js::usize_of(js::i64_of(x))))
        .filter(|f| jv::truthy(Some(f)));
    let tris = face_tris(&b, pick);
    if (b.exact || b.named)
        && let Some(f) = face
    {
        jv::set(&mut out, "type", f.get("type").cloned().unwrap_or(Value::Null));
        jv::set(&mut out, "area", f.get("area").cloned().unwrap_or(Value::Null));
        jv::set(&mut out, "p", jv::pt3(w(&m, p3(f.get("at")))));
        jv::set(&mut out, "name", f.get("name").cloned().unwrap_or(Value::Null));
        if jv::s(f, "type") == "plane" {
            jv::set(&mut out, "n", jv::pt3(wd(&m, p3(f.get("n")))));
            jv::set(&mut out, "o", jv::pt3(w(&m, p3(f.get("o")))));
        }
        if jv::s(f, "type") == "cylinder" {
            let ax = f.get("axis");
            jv::set(&mut out, "r", f.get("r").cloned().unwrap_or(Value::Null));
            jv::set(
                &mut out,
                "axisLine",
                jv::obj(vec![
                    ("o", jv::pt3(w(&m, p3(ax.and_then(|a| a.get("o")))))),
                    ("d", jv::pt3(wd(&m, p3(ax.and_then(|a| a.get("d")))))),
                ]),
            );
        }
        // 0.16 MW.1508: a turned free-form face reads its radius where it was clicked, from its exact record
        if let Some(surf) = f.get("surf").filter(|s| jv::is_str(s.get("type"), "revolution"))
            && pick.get("local").is_some_and(|l| jv::truthy(Some(l)))
            && let Some(s) = surfaces::read_surface(surf)
        {
            let (so, sd) = (p3(surf.get("o")), p3(surf.get("d")));
            let q = surfaces::closest_on_surface(&s, p3(pick.get("local"))).p;
            let vv = v::sub(q, so);
            let foot = v::add(so, v::mul(sd, v::dot(vv, sd)));
            jv::set(&mut out, "p", jv::pt3(w(&m, q)));
            jv::set(&mut out, "r", jv::num(v::len(v::sub(q, foot))));
            jv::set(&mut out, "axisLine", jv::obj(vec![("o", jv::pt3(w(&m, so))), ("d", jv::pt3(wd(&m, sd)))]));
        }
    } else {
        let mut area = 0.0;
        let mut nsum = [0.0; 3];
        for &t in &tris {
            let x = tri_vec(&b, t);
            area += v::len(x) / 2.0;
            nsum = v::add(nsum, x);
        }
        let local = p3(pick.get("local"));
        jv::set(&mut out, "type", "facets".into());
        jv::set(&mut out, "area", jv::num(area));
        jv::set(&mut out, "exact", false.into());
        jv::set(&mut out, "p", jv::pt3(w(&m, local)));
        if v::len(nsum) > 0.999 * 2.0 * area {
            jv::set(&mut out, "type", "plane".into());
            jv::set(&mut out, "n", jv::pt3(wd(&m, nsum)));
            jv::set(&mut out, "o", jv::pt3(w(&m, local)));
        }
    }
    let ty = jv::s(&out, "type").to_string();
    if ty == "plane"
        && let Some(loops) = boundary_of_in(&b, exact_edges(build), &tris)
    {
        jv::set(&mut out, "loops", loops);
    }
    if ty != "cylinder" && facet_strip(&b, &tris) {
        jv::set(&mut out, "curved", true.into());
    }
    out
}

/// A height that counts as lying on the plate: neither above nor below.
pub const ON_PLATE: f64 = 5e-5;

/// What `boundsOf(mesh, what, matrix)` takes: `{ edge }` that edge's drawn segments, `{ tris }`, neither = every triangle; `points`
/// more points (part coordinates).
#[derive(Clone, Copy, Debug, Default)]
pub struct What<'a> {
    pub edge: Option<f64>,
    pub tris: Option<&'a [usize]>,
    pub points: Option<&'a [V3]>,
}

/// `boundsOf(mesh, what, matrix)`: the box round some of a mesh in world coordinates → `(min, max)` or none. `min[1]` is the height of
/// the lowest point; a curve is as low as its lowest sampled point.
pub fn bounds_of(b: &BuildM, what: What, matrix: Option<&M4>) -> Option<(V3, V3)> {
    let mm = matrix.copied().unwrap_or(IDENT);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut add = |x: f64, y: f64, z: f64| {
        for k in 0..3 {
            let vv = mm[k] * x + mm[4 + k] * y + mm[8 + k] * z + mm[12 + k];
            if vv < lo[k] {
                lo[k] = vv;
            }
            if vv > hi[k] {
                hi[k] = vv;
            }
        }
    };
    let tri = |t: usize, add: &mut dyn FnMut(f64, f64, f64)| {
        for p in tri_pts(b, t) {
            add(p[0], p[1], p[2]);
        }
    };
    if what.edge.is_some() || what.points.is_some() {
        if let (Some(e), Some(s), Some(se)) = (what.edge, &b.edge_segs, &b.seg_edge) {
            for (k, x) in se.iter().enumerate() {
                if *x == e {
                    let g = |j: usize| s.get(k.saturating_mul(6).saturating_add(j)).copied().unwrap_or(f64::NAN);
                    add(g(0), g(1), g(2));
                    add(g(3), g(4), g(5));
                }
            }
        }
        for p in what.points.unwrap_or(&[]) {
            add(p[0], p[1], p[2]);
        }
    } else if let Some(ts) = what.tris {
        for &t in ts {
            tri(t, &mut add);
        }
    } else {
        for t in 0..b.indices.len() / 3 {
            tri(t, &mut add);
        }
    }
    if lo[1] == f64::INFINITY { None } else { Some((lo, hi)) }
}

// ---------------------------------------------------------------- round things

/// `roundOf(inf)` (0.16 MW.1252): what of a pick is round → `(c on the axis, d axis, r, at)`.
pub fn round_of(inf: &Value) -> Option<(V3, V3, f64, V3)> {
    let face = inf.get("face").filter(|f| jv::truthy(Some(f)));
    let f = face.unwrap_or(inf);
    let r = jv::n(f, "r");
    if let Some(al) = f.get("axisLine").filter(|a| jv::truthy(Some(a)))
        && r > 0.0
    {
        return Some((p3(al.get("o")), p3(al.get("d")), r, p3(if face.is_some() { inf.get("p") } else { f.get("p") })));
    }
    if f.get("centre").is_some_and(|c| jv::truthy(Some(c))) && f.get("axis").is_some_and(|c| jv::truthy(Some(c))) && r > 0.0 {
        return Some((p3(f.get("centre")), p3(f.get("axis")), r, p3(f.get("centre"))));
    }
    None
}

/// `roundPair(ia, ib)` (0.16 MW.1252): nearest, centre and farthest of two round things → none, `{ skew: true }` or `{ round }`.
pub fn round_pair(ia: &Value, ib: &Value) -> Option<Value> {
    let (a, b) = (round_of(ia)?, round_of(ib)?);
    if (v::dot(a.1, b.1).abs() - 1.0).abs() >= 1e-9 {
        return Some(jv::obj(vec![("skew", true.into())]));
    }
    let n = a.1;
    let flat = |p: V3, o: V3| v::sub(p, v::mul(n, v::dot(v::sub(p, o), n)));
    let c1 = v::add(a.0, v::mul(n, v::dot(v::sub(a.3, a.0), n)));
    let c2 = flat(b.0, c1);
    let (r1, r2) = (a.2, b.2);
    let tol = 1e-7 * js::max(1.0, js::max(r1, r2));
    let ww = v::sub(c2, c1);
    let mut d = v::len(ww);
    let mut u;
    if d > tol {
        u = v::mul(ww, 1.0 / d);
    } else {
        // one centre: any direction square to the axis, the clicked spot's where there is one
        d = 0.0;
        u = flat(v::sub(a.3, c1), [0.0, 0.0, 0.0]);
        if v::len(u) <= tol {
            u = v::cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        }
        u = v::norm(u);
    }
    let on = |c: V3, k: f64| v::add(c, v::mul(u, k));
    let (mut nearest, near);
    if d >= r1 + r2 - tol {
        nearest = d - r1 - r2;
        near = [on(c1, r1), on(c2, -r2)];
    } else if d <= (r1 - r2).abs() + tol {
        nearest = (r1 - r2).abs() - d;
        let s = if r1 >= r2 { 1.0 } else { -1.0 };
        near = [on(c1, s * r1), on(c2, s * r2)];
    } else {
        let aa = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
        let h = js::sqrt(js::max(0.0, r1 * r1 - aa * aa));
        let q = v::add(on(c1, aa), v::mul(v::norm(v::cross(n, u)), h));
        nearest = 0.0;
        near = [q, q];
    }
    if nearest < tol {
        nearest = 0.0;
    }
    let pj = |p: [V3; 2]| Value::Array(vec![jv::pt3(p[0]), jv::pt3(p[1])]);
    Some(jv::obj(vec![(
        "round",
        jv::obj(vec![
            ("nearest", jv::num(nearest)),
            ("centre", jv::num(d)),
            ("farthest", jv::num(d + r1 + r2)),
            ("d", jv::num(d)),
            ("p", jv::obj(vec![("nearest", pj(near)), ("centre", pj([c1, c2])), ("farthest", pj([on(c1, -r1), on(c2, r2)]))])),
        ]),
    )]))
}

/// `MAINS`.
pub const MAINS: [&str; 3] = ["nearest", "centre", "farthest"];

/// `mainOf(res, main)`: the chosen main distance of a pair → `{ distance, p1, p2 }` or none (not two round things).
pub fn main_of(res: &Value, main: &str) -> Option<Value> {
    let r = res.get("round").filter(|r| jv::truthy(Some(r)))?;
    let k = if MAINS.contains(&main) { main } else { "nearest" };
    let p = r.get("p")?.get(k)?;
    Some(jv::obj(vec![
        ("distance", r.get(k).cloned().unwrap_or(Value::Null)),
        ("p1", p.get(0).cloned().unwrap_or(Value::Null)),
        ("p2", p.get(1).cloned().unwrap_or(Value::Null)),
    ]))
}

// ---------------------------------------------------------------- words in the part's units

/// The units a measurement is written in: the part's units object, and `both` (0.15 MW.736: each length is also written in the other
/// system).
#[derive(Clone, Debug, Default)]
pub struct MUnits {
    pub u: Option<Units>,
    pub both: bool,
}

impl MUnits {
    /// From the JS object `{ unit, style?, step?, dual?, places?, both?, name?, mark?, mm? }`; none for a missing or empty one.
    pub fn from_json(x: Option<&Value>) -> MUnits {
        let Some(o) = x.filter(|o| jv::truthy(Some(o))) else { return MUnits::default() };
        let unit = jv::s(o, "unit").to_string();
        let own =
            (unit == "own").then(|| Own { name: jv::s(o, "name").to_string(), mark: jv::s(o, "mark").to_string(), mm: jv::n(o, "mm") });
        let places =
            jv::as_num(o.get("places")).filter(|p| js::is_integer(*p) && *p >= 0.0).map(|p| u32::try_from(js::i64_of(p)).unwrap_or(0));
        let u = Units {
            unit,
            style: o.get("style").and_then(Value::as_str).map(str::to_string),
            step: jv::as_num(o.get("step")).map(|s| u32::try_from(js::i64_of(s)).unwrap_or(0)),
            dual: jv::truthy(o.get("dual")),
            own,
            places,
        };
        MUnits { u: Some(u), both: jv::truthy(o.get("both")) }
    }
}

/// `f(v, dp)`: a figure without trailing zeros; nothing for a missing or non-finite one.
fn fnum(x: f64, dp: usize) -> String {
    if x.is_finite() { js::num_str(js::fixed_num(x, dp)) } else { String::new() }
}

/// `wordsOf(units)`: the writers for one system.
struct Wo {
    /// `w.u`: the units object when they matter (a metric pick, or inches), else none (millimeters).
    u: Option<Units>,
    metric: bool,
    pl: Option<usize>,
}

impl Wo {
    fn of(units: Option<&Units>) -> Wo {
        let pl = units.and_then(|u| u.places).map(|p| p as usize);
        if du::is_metric_pick(units) {
            return Wo { u: units.cloned(), metric: true, pl };
        }
        Wo { u: if du::is_inch(units) { units.cloned() } else { None }, metric: false, pl }
    }
    fn g(&self, x: f64, dp: usize) -> String {
        match self.pl {
            None => fnum(x, dp),
            Some(p) => {
                if x.is_finite() {
                    js::to_fixed(x, p)
                } else {
                    String::new()
                }
            }
        }
    }
    fn is_ftin(&self) -> bool {
        self.u.as_ref().is_some_and(|u| u.unit == "ftin")
    }
    fn is_frac(&self) -> bool {
        self.u.as_ref().is_some_and(|u| u.style.as_deref() == Some("fraction"))
    }
    fn num(&self, x: f64) -> String {
        let u = self.u.as_ref();
        if self.is_frac() {
            return du::figure(x, u, FigureOpts::default());
        }
        match self.pl {
            Some(p) => {
                if self.is_ftin() {
                    du::figure(x, u, FigureOpts { dec: Some(u32::try_from(p).unwrap_or(0)), ..FigureOpts::default() })
                } else {
                    js::to_fixed(x / 25.4, p)
                }
            }
            None => du::figure(x, u, FigureOpts { dec: Some(4), ..FigureOpts::default() }),
        }
    }
    fn len(&self, x: f64) -> String {
        if self.metric {
            let u = self.u.as_ref();
            let k = du::per_of(u);
            let dp = self.pl.unwrap_or(if u.is_some_and(|u| u.unit == "m") { 6 } else { 4 });
            return if x.is_finite() { format!("{} {}", self.g(x / k, dp), du::mark_for(u)) } else { String::new() };
        }
        if self.u.is_none() {
            return format!("{} mm", self.g(x, 4));
        }
        if !x.is_finite() {
            return String::new();
        }
        if self.is_frac() { self.num(x) } else { format!("{}{}", self.num(x), if self.is_ftin() { "" } else { " in" }) }
    }
    fn point(&self, p: V3) -> String {
        if self.metric {
            let u = self.u.as_ref();
            let k = du::per_of(u);
            let dp = self.pl.unwrap_or(if u.is_some_and(|u| u.unit == "m") { 6 } else { 4 });
            return format!("{} {}", p.iter().map(|c| self.g(c / k, dp)).collect::<Vec<_>>().join(", "), du::mark_for(u));
        }
        if self.u.is_none() {
            return if self.pl.is_none() {
                format!("{}, {}, {}", fnum(p[0], 4), fnum(p[1], 4), fnum(p[2], 4))
            } else {
                p.iter().map(|c| self.g(*c, 4)).collect::<Vec<_>>().join(", ")
            };
        }
        let tail = if self.is_frac() || self.is_ftin() { "" } else { " in" };
        format!("{}{tail}", p.iter().map(|c| self.num(*c)).collect::<Vec<_>>().join(", "))
    }
    fn area(&self, x: f64, dp: usize) -> String {
        if self.metric {
            let u = self.u.as_ref();
            let k = du::per_of(u);
            let d = self.pl.unwrap_or(if u.is_some_and(|u| u.unit == "m") { 6 } else { 4 });
            return format!("{} {}²", self.g(x / (k * k), d), du::mark_for(u));
        }
        if self.u.is_none() { format!("{} mm²", self.g(x, dp)) } else { format!("{} in²", self.g(x / (25.4 * 25.4), 4)) }
    }
    fn volume(&self, x: f64, dp: usize) -> String {
        if self.metric {
            let u = self.u.as_ref();
            let k = du::per_of(u);
            let d = self.pl.unwrap_or(if u.is_some_and(|u| u.unit == "m") { 6 } else { 4 });
            return format!("{} {}³", self.g(x / (k * k * k), d), du::mark_for(u));
        }
        if self.u.is_none() { format!("{} mm³", self.g(x, dp)) } else { format!("{} in³", self.g(x / (25.4 * 25.4 * 25.4), 4)) }
    }
    /// A row, with what a fraction rounded away as a third entry (not for a metric pick).
    fn row(&self, label: String, x: f64, text: String) -> Vec<String> {
        if !self.metric
            && let Some(u) = &self.u
            && let Some((inch, mm)) = du::rounded_from(x, Some(u))
        {
            return vec![label, text, tr("draw.units.exact", &[("inch", F::from(inch.as_str())), ("mm", F::from(mm.as_str()))])];
        }
        vec![label, text]
    }
}

/// `words(units)`: the writers, with `both` systems when the units ask.
pub struct Words {
    w: Wo,
    /// `both`: (the mark of bare millimeters, the other system's writers).
    both: Option<(String, Wo)>,
}

impl Words {
    pub fn new(units: &MUnits) -> Words {
        let w = Wo::of(units.u.as_ref());
        if !units.both {
            return Words { w, both: None };
        }
        let u = units.u.as_ref();
        let bare = if u.is_none_or(|x| x.unit.is_empty() || x.unit == "mm") { " mm" } else { "" };
        let other = if du::is_inch(u) || u.is_some_and(|x| x.unit == "ft") {
            Wo::of(None)
        } else {
            Wo::of(Some(&Units { unit: "in".into(), style: None, step: None, dual: false, own: None, places: None }))
        };
        Words { w, both: Some((bare.to_string(), other)) }
    }
    /// `w.u` is truthy.
    pub fn has_units(&self) -> bool {
        self.w.u.is_some()
    }
    pub fn len(&self, x: f64) -> String {
        match &self.both {
            None => self.w.len(x),
            Some((_, o)) => {
                let a = self.w.len(x);
                if a.is_empty() { a } else { format!("{a} ({})", o.len(x)) }
            }
        }
    }
    pub fn point(&self, p: V3) -> String {
        match &self.both {
            None => self.w.point(p),
            Some((bare, o)) => format!("{}{bare} ({})", self.w.point(p), o.point(p)),
        }
    }
    pub fn area(&self, x: f64, dp: usize) -> String {
        self.w.area(x, dp)
    }
    pub fn volume(&self, x: f64, dp: usize) -> String {
        self.w.volume(x, dp)
    }
    /// `w.row(label, v, text = w.len(v))`.
    pub fn row(&self, label: &str, x: f64, text: Option<String>) -> Vec<String> {
        let t = text.unwrap_or_else(|| self.len(x));
        self.w.row(label.to_string(), x, t)
    }
}

/// `lengthWords(mm, units)` (0.14 MW.262).
pub fn length_words(mm: f64, units: &MUnits) -> String {
    Words::new(units).len(mm)
}
/// `areaWords(mm2, units)` (0.14 MW.279).
pub fn area_words(mm2: f64, units: &MUnits) -> String {
    Words::new(units).area(mm2, 3)
}
/// `volumeWords(mm3, units)` (0.16 MW.1021).
pub fn volume_words(mm3: f64, units: &MUnits) -> String {
    Words::new(units).volume(mm3, 3)
}

/// `plateRow(r, w, y)` (0.15 MW.736): the plate is the floor the part stands on: the world's XZ plane (Y is up). No row for what lies on it.
pub fn plate_row(rows: &mut Vec<Vec<String>>, wd: &Words, y: f64) {
    if y.abs() >= ON_PLATE {
        let label = tr(if y > 0.0 { "model.measure.row.above_plate" } else { "model.measure.row.below_plate" }, &[]);
        rows.push(wd.row(&label, y.abs(), None));
    }
}

/// `plateWords(y, units)` (0.15): the words of the label that follows a selected edge or body; empty when it lies on the plate.
pub fn plate_words(y: Option<f64>, units: &MUnits) -> String {
    let Some(y) = y.filter(|y| y.is_finite() && y.abs() >= ON_PLATE) else { return String::new() };
    let v = Words::new(units).len(y.abs());
    tr(if y > 0.0 { "model.plate.above" } else { "model.plate.below" }, &[("v", F::from(v.as_str()))])
}

/// What `quickWords` answers for one edge.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickOne {
    pub length: String,
    /// `round: { diameter }` (a full circle) or `{ radius }` (an arc).
    pub diameter: Option<String>,
    pub radius: Option<String>,
}

/// What `quickWords` answers: one edge → `one`; several → `each` (empty above `QUICK_MAX`), `total`, `count`.
#[derive(Clone, Debug, PartialEq)]
pub struct Quick {
    pub one: Option<QuickOne>,
    pub each: Vec<QuickOne>,
    pub total: String,
    pub count: usize,
}

/// `QUICK_MAX`.
pub const QUICK_MAX: usize = 20;

/// `quickWords(edges, units)` (0.16 MW.1574): the words of the labels beside selected edges; `edges` are `info()` of each edge (`length`,
/// `r`, `full`). Millimeters are written to two places unless the part keeps its own.
pub fn quick_words(edges: &[Value], units: &MUnits) -> Quick {
    let mm = units.u.as_ref().is_none_or(|u| u.unit.is_empty() || u.unit == "mm");
    let own_places = units.u.as_ref().is_some_and(|u| u.places.is_some());
    let words = Words::new(units);
    let len = |x: f64| words.len(if mm && !own_places { js::round(x * 100.0) / 100.0 } else { x });
    let one = |e: &Value| -> QuickOne {
        let mut o = QuickOne { length: len(jv::n(e, "length")), diameter: None, radius: None };
        if let Some(r) = jv::as_num(e.get("r")) {
            if jv::truthy(e.get("full")) {
                o.diameter = Some(diameter_text(&len(2.0 * r), ""));
            } else {
                o.radius = Some(tr("model.quick.radius", &[("v", F::from(len(r).as_str()))]));
            }
        }
        o
    };
    if edges.len() == 1 {
        return Quick { one: Some(one(&edges[0])), each: Vec::new(), total: String::new(), count: 1 };
    }
    let total = len(edges.iter().fold(0.0, |s, e| s + jv::n(e, "length")));
    Quick {
        one: None,
        each: if edges.len() > QUICK_MAX { Vec::new() } else { edges.iter().map(one).collect() },
        total: tr("model.quick.total", &[("count", F::from(edges.len())), ("total", F::from(total.as_str()))]),
        count: edges.len(),
    }
}

/// `stabilityRows(s, units)` (0.14 MW.204): rows for a `stability()` result: support area, height of the center of mass, tipping angle.
/// `s` is the result object (`unstable`, `area`, `height`, `inside`, `tipAngle`); none gives no rows.
pub fn stability_rows(s: Option<&Value>, units: &MUnits) -> Vec<Vec<String>> {
    let mut r: Vec<Vec<String>> = Vec::new();
    let Some(s) = s.filter(|s| jv::truthy(Some(s))) else { return r };
    let wd = Words::new(units);
    let unstable = s.get("unstable").filter(|u| jv::truthy(Some(u)));
    if unstable.is_none() {
        r.push(vec![tr("stab.row.area", &[]), wd.area(jv::n(s, "area"), 3)]);
    }
    r.push(wd.row(&tr("stab.row.height", &[]), jv::n(s, "height"), None));
    if let Some(u) = unstable {
        r.push(vec![tr("stab.row.result", &[]), tr(&format!("stab.rests_{}", js::str_of(Some(u))), &[])]);
    } else if !jv::truthy(s.get("inside")) {
        r.push(vec![tr("stab.row.result", &[]), tr("stab.falls", &[])]);
    } else {
        r.push(vec![tr("stab.row.angle", &[]), format!("{}°", js::to_fixed(jv::n(s, "tipAngle"), 1))]);
        r.push(vec![tr("stab.row.result", &[]), tr("stab.tips", &[])]);
    }
    r
}
