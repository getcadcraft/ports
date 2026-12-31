//! print-objects.js (0.16 MW.1302, 0.17.0): which bodies of a part are printed together as one object. A body set into a bigger one
//! (an inlay, a colour part in a pocket) is saved in the 3MF as a part of that object, with its own colour.
//!
//! [`find_groups`] finds the groups from the bodies' triangles: a body goes into a host when it is smaller by volume and either (a) its
//! box lies in the host's box grown by `tol` and every sampled corner lies inside or on the host (`'in'`), or (b) at least a tenth of its
//! own surface lies flat on the host with no gap above `tol` (`'flat'`). The biggest fitting host wins; a part of a part joins the top
//! host (one level only). The other functions take and give JSON: groups `{ host, parts: [id], why: { id: 'in'|'flat'|'hand' } }`, the
//! choice kept with the part `{ off, one, alone: [id], into: { id: hostId } }`, and the objects of a 3MF.

use crate::{js, jv};
use serde_json::Value;

/// A gap up to this (mm) is touching.
pub const TOL: f64 = 0.05;
/// (b): this part of the body's own surface.
pub const FLAT_SHARE: f64 = 0.1;
const INSIDE_SAMPLES: usize = 240;
const CONTACT_SAMPLES: f64 = 600.0;
const LIMIT: usize = 2000;

/// A body: its id and its triangles.
#[derive(Clone, Debug)]
pub struct Body {
    pub id: String,
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
}

impl Body {
    /// A body from `{ id, mesh: { positions, indices } }` or `{ id, positions, indices }`.
    pub fn from_value(b: &Value) -> Body {
        let m = b.get("mesh").filter(|m| jv::truthy(Some(m))).unwrap_or(b);
        let positions = jv::arr(m.get("positions")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
        let indices = jv::arr(m.get("indices"))
            .iter()
            .map(|x| jv::as_num(Some(x)).map_or(0, |n| js::usize_of(js::i64_of(n)).try_into().unwrap_or(0)))
            .collect();
        Body { id: js::string_of(b.get("id")), positions, indices }
    }
}

struct Mesh {
    id: String,
    n: usize,
    t: Vec<f64>,
    nrm: Vec<f64>,
    a: Vec<f64>,
    min: [f64; 3],
    max: [f64; 3],
    volume: f64,
    area: f64,
    bx: Option<Vec<f64>>,
}

/// Box, volume, area and triangles (9 numbers each) with unit normals.
fn read(body: &Body) -> Mesh {
    let n = body.indices.len() / 3;
    let mut t = vec![0.0; n * 9];
    let mut nrm = vec![0.0; n * 3];
    let mut a = vec![0.0; n];
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for tr in 0..n {
        for k in 0..3 {
            let v = body.indices.get(tr * 3 + k).map_or(0, |i| usize::try_from(*i).unwrap_or(0)) * 3;
            for c in 0..3 {
                let x = body.positions.get(v + c).copied().unwrap_or(f64::NAN);
                if let Some(s) = t.get_mut(tr * 9 + k * 3 + c) {
                    *s = x;
                }
                if x < min[c] {
                    min[c] = x;
                }
                if x > max[c] {
                    max[c] = x;
                }
            }
        }
    }
    let (mut volume, mut area) = (0.0, 0.0);
    let g = |i: usize| t.get(i).copied().unwrap_or(f64::NAN);
    let o = if n > 0 { [g(0), g(1), g(2)] } else { [0.0; 3] };
    for tr in 0..n {
        let i = tr * 9;
        let (ax, ay, az) = (g(i) - o[0], g(i + 1) - o[1], g(i + 2) - o[2]);
        let (bx, by, bz) = (g(i + 3) - o[0], g(i + 4) - o[1], g(i + 5) - o[2]);
        let (cx, cy, cz) = (g(i + 6) - o[0], g(i + 7) - o[1], g(i + 8) - o[2]);
        volume += (ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx)) / 6.0;
        let (ux, uy, uz, vx, vy, vz) = (bx - ax, by - ay, bz - az, cx - ax, cy - ay, cz - az);
        let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        let l = js::hypot3(nx, ny, nz);
        if let Some(s) = a.get_mut(tr) {
            *s = l / 2.0;
        }
        area += l / 2.0;
        if l > 0.0 {
            for (c, v) in [nx, ny, nz].iter().enumerate() {
                if let Some(s) = nrm.get_mut(tr * 3 + c) {
                    *s = v / l;
                }
            }
        }
    }
    Mesh { id: body.id.clone(), n, t, nrm, a, min, max, volume: js::abs(volume), area, bx: None }
}

/// Squared distance from `p` to the triangle at `t[i..i + 9]` (the closest point by regions of the triangle).
fn dist2(p: [f64; 3], t: &[f64], i: usize) -> f64 {
    let g = |k: usize| t.get(i + k).copied().unwrap_or(f64::NAN);
    let (ax, ay, az) = (g(0), g(1), g(2));
    let (abx, aby, abz) = (g(3) - ax, g(4) - ay, g(5) - az);
    let (acx, acy, acz) = (g(6) - ax, g(7) - ay, g(8) - az);
    let (apx, apy, apz) = (p[0] - ax, p[1] - ay, p[2] - az);
    let at = |s: f64, t: f64| {
        let (x, y, z) = (apx - abx * s - acx * t, apy - aby * s - acy * t, apz - abz * s - acz * t);
        x * x + y * y + z * z
    };
    let d1 = abx * apx + aby * apy + abz * apz;
    let d2 = acx * apx + acy * apy + acz * apz;
    if d1 <= 0.0 && d2 <= 0.0 {
        return at(0.0, 0.0);
    }
    let (bpx, bpy, bpz) = (apx - abx, apy - aby, apz - abz);
    let d3 = abx * bpx + aby * bpy + abz * bpz;
    let d4 = acx * bpx + acy * bpy + acz * bpz;
    if d3 >= 0.0 && d4 <= d3 {
        return at(1.0, 0.0);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return at(d1 / (d1 - d3), 0.0);
    }
    let (cpx, cpy, cpz) = (apx - acx, apy - acy, apz - acz);
    let d5 = abx * cpx + aby * cpy + abz * cpz;
    let d6 = acx * cpx + acy * cpy + acz * cpz;
    if d6 >= 0.0 && d5 <= d6 {
        return at(0.0, 1.0);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return at(0.0, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / (d4 - d3 + (d5 - d6));
        return at(1.0 - w, w);
    }
    let den = 1.0 / (va + vb + vc);
    at(vb * den, vc * den)
}

fn boxes(m: &Mesh) -> Vec<f64> {
    let mut bx = vec![0.0; m.n * 6];
    for t in 0..m.n {
        for c in 0..3 {
            let g = |k: usize| m.t.get(t * 9 + k + c).copied().unwrap_or(f64::NAN);
            let (a, b, d) = (g(0), g(3), g(6));
            if let Some(s) = bx.get_mut(t * 6 + c) {
                *s = js::min(a, js::min(b, d));
            }
            if let Some(s) = bx.get_mut(t * 6 + 3 + c) {
                *s = js::max(a, js::max(b, d));
            }
        }
    }
    bx
}

/// Is `p` on the surface of `m` (within `tol`)? With `normal`, only on a face that lies the same way or the opposite way.
fn on_surface(m: &Mesh, p: [f64; 3], tol: f64, normal: Option<[f64; 3]>) -> bool {
    let empty = Vec::new();
    let bx = m.bx.as_ref().unwrap_or(&empty);
    let t2 = tol * tol;
    for t in 0..m.n {
        let j = t * 6;
        let b = |k: usize| bx.get(j + k).copied().unwrap_or(f64::NAN);
        if p[0] < b(0) - tol || p[0] > b(3) + tol || p[1] < b(1) - tol || p[1] > b(4) + tol || p[2] < b(2) - tol || p[2] > b(5) + tol {
            continue;
        }
        if let Some(nm) = normal {
            let g = |k: usize| m.nrm.get(t * 3 + k).copied().unwrap_or(f64::NAN);
            if js::abs(g(0) * nm[0] + g(1) * nm[1] + g(2) * nm[2]) < 0.99 {
                continue;
            }
        }
        if dist2(p, &m.t, t * 9) <= t2 {
            return true;
        }
    }
    false
}

/// Ray parity along a skew direction: a ray that would run along the faces of a box part is not used.
fn inside(m: &Mesh, p: [f64; 3]) -> bool {
    let (dx, dy, dz) = (0.577_312_3, 0.577_491_1, 0.577_247_4);
    let mut hits = 0usize;
    for t in 0..m.n {
        let i = t * 9;
        let g = |k: usize| m.t.get(i + k).copied().unwrap_or(f64::NAN);
        let (ex, ey, ez) = (g(3) - g(0), g(4) - g(1), g(5) - g(2));
        let (fx, fy, fz) = (g(6) - g(0), g(7) - g(1), g(8) - g(2));
        let (hx, hy, hz) = (dy * fz - dz * fy, dz * fx - dx * fz, dx * fy - dy * fx);
        let det = ex * hx + ey * hy + ez * hz;
        if js::abs(det) < 1e-14 {
            continue;
        }
        let (sx, sy, sz) = (p[0] - g(0), p[1] - g(1), p[2] - g(2));
        let u = (sx * hx + sy * hy + sz * hz) / det;
        if u < 0.0 || u > 1.0 {
            continue;
        }
        let (qx, qy, qz) = (sy * ez - sz * ey, sz * ex - sx * ez, sx * ey - sy * ex);
        let v = (dx * qx + dy * qy + dz * qz) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        if (fx * qx + fy * qy + fz * qz) / det > 0.0 {
            hits += 1;
        }
    }
    hits % 2 == 1
}

/// The corners of a body, spread evenly over the list when there are many. Not the middles of its faces: the open face of a flush inlay
/// lies over the pocket, on nothing.
fn inside_points(m: &Mesh) -> Vec<[f64; 3]> {
    let mut seen: Vec<(String, String, String)> = Vec::new();
    let mut all: Vec<[f64; 3]> = Vec::new();
    let mut i = 0;
    while i + 2 < m.t.len() {
        let (x, y, z) = (
            m.t.get(i).copied().unwrap_or(f64::NAN),
            m.t.get(i + 1).copied().unwrap_or(f64::NAN),
            m.t.get(i + 2).copied().unwrap_or(f64::NAN),
        );
        let k = (js::num_str(x), js::num_str(y), js::num_str(z));
        if !seen.contains(&k) {
            seen.push(k);
            all.push([x, y, z]);
        }
        i += 3;
    }
    if all.len() <= INSIDE_SAMPLES {
        return all;
    }
    let step = js::f(all.len()) / js::f(INSIDE_SAMPLES);
    (0..INSIDE_SAMPLES).filter_map(|i| js::idx((js::f(i) * step).floor()).and_then(|k| all.get(k).copied())).collect()
}

/// The part of `m`'s surface that lies flat on `host`: every triangle cut into k x k small ones by its share of the area, each asked at
/// its centre.
fn flat_share(m: &Mesh, host: &Mesh, tol: f64) -> f64 {
    if !(m.area > 0.0) {
        return 0.0;
    }
    let stride = js::max(1.0, (js::f(m.n) / CONTACT_SAMPLES).ceil());
    let stride = js::idx(stride).unwrap_or(1).max(1);
    let (mut touching, mut asked) = (0.0, 0.0);
    let mut t = 0;
    while t < m.n {
        let at_t = m.a.get(t).copied().unwrap_or(f64::NAN);
        if at_t > 0.0 {
            let i = t * 9;
            let g = |k: usize| m.nrm.get(t * 3 + k).copied().unwrap_or(f64::NAN);
            let normal = [g(0), g(1), g(2)];
            let k = js::max(1.0, js::min(8.0, js::round(js::sqrt(CONTACT_SAMPLES * at_t / m.area / 2.0)) * 2.0));
            let pt = |a: f64, b: f64| {
                let h = |c: usize| m.t.get(i + c).copied().unwrap_or(f64::NAN);
                [0, 1, 2].map(|c| h(c) + (h(3 + c) - h(c)) * a + (h(6 + c) - h(c)) * b)
            };
            let (mut hit, mut total) = (0.0, 0.0);
            let mut u = 0.0;
            while u < k {
                let mut v = 0.0;
                while u + v < k {
                    total += 1.0;
                    if on_surface(host, pt((u + 1.0 / 3.0) / k, (v + 1.0 / 3.0) / k), tol, Some(normal)) {
                        hit += 1.0;
                    }
                    if u + v < k - 1.0 {
                        total += 1.0;
                        if on_surface(host, pt((u + 2.0 / 3.0) / k, (v + 2.0 / 3.0) / k), tol, Some(normal)) {
                            hit += 1.0;
                        }
                    }
                    v += 1.0;
                }
                u += 1.0;
            }
            touching += at_t * hit / total;
            asked += at_t;
        }
        t += stride;
    }
    if asked > 0.0 { touching / asked } else { 0.0 }
}

/// How `m` belongs in `host`: 'in', 'flat' or None.
fn fits(m: &Mesh, host: &mut Mesh, tol: f64) -> Option<&'static str> {
    if !(m.volume < host.volume * (1.0 - 1e-9)) || m.n == 0 {
        return None;
    }
    if (0..3).any(|c| m.min[c] > host.max[c] + tol || m.max[c] < host.min[c] - tol) {
        return None;
    }
    if host.bx.is_none() {
        host.bx = Some(boxes(host));
    }
    let boxed = (0..3).all(|c| m.min[c] >= host.min[c] - tol && m.max[c] <= host.max[c] + tol);
    if boxed && inside_points(m).iter().all(|p| on_surface(host, *p, tol, None) || inside(host, *p)) {
        return Some("in");
    }
    if flat_share(m, host, tol) >= FLAT_SHARE { Some("flat") } else { None }
}

/// An ordered map of id to id (the JS `Map`).
type Pairs = Vec<(String, String)>;
fn put(m: &mut Pairs, k: &str, v: &str) {
    match m.iter_mut().find(|(a, _)| a == k) {
        Some(e) => e.1 = v.to_string(),
        None => m.push((k.to_string(), v.to_string())),
    }
}
fn get<'a>(m: &'a Pairs, k: &str) -> Option<&'a str> {
    m.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
}

fn collect(host_of: &Pairs, why: &Pairs) -> Vec<Value> {
    let mut groups: Vec<(String, Vec<String>, Vec<(String, String)>)> = Vec::new();
    for (id, host) in host_of {
        let at = match groups.iter().position(|g| g.0 == *host) {
            Some(i) => i,
            None => {
                groups.push((host.clone(), Vec::new(), Vec::new()));
                groups.len() - 1
            }
        };
        if let Some(g) = groups.get_mut(at) {
            g.1.push(id.clone());
            let w = get(why, id).unwrap_or("").to_string();
            match g.2.iter_mut().find(|(k, _)| k == id) {
                Some(e) => e.1 = w,
                None => g.2.push((id.clone(), w)),
            }
        }
    }
    groups.sort_by(|a, b| js::cmp16(&a.0, &b.0));
    groups
        .into_iter()
        .map(|(host, mut parts, w)| {
            parts.sort_by(|a, b| js::cmp16(a, b));
            let mut o = jv::obj(vec![]);
            for (k, v) in &w {
                jv::set(&mut o, k, v.clone().into());
            }
            jv::obj(vec![("host", host.into()), ("parts", jv::strs(&parts)), ("why", o)])
        })
        .collect()
}

/// `findGroups(bodies, { tol })`: `[{ host, parts: [id], why: { id: 'in' | 'flat' } }]`. The order of the bodies does not matter.
pub fn find_groups(bodies: &[Body], tol: f64) -> Vec<Value> {
    let mut list: Vec<Mesh> = bodies.iter().map(read).collect();
    list.sort_by(|a, b| {
        (b.volume - a.volume).partial_cmp(&0.0).filter(|o| *o != std::cmp::Ordering::Equal).unwrap_or_else(|| js::cmp16(&a.id, &b.id))
    });
    let (mut host_of, mut why): (Pairs, Pairs) = (Vec::new(), Vec::new());
    for i in 0..list.len() {
        let (before, rest) = list.split_at_mut(i);
        let Some(m) = rest.first() else { continue };
        for h in before.iter_mut() {
            let Some(how) = fits(m, h, tol) else { continue };
            let top = get(&host_of, &h.id).unwrap_or(&h.id).to_string();
            put(&mut host_of, &m.id, &top);
            put(&mut why, &m.id, how);
            break;
        }
    }
    collect(&host_of, &why)
}

fn good(s: &Value) -> bool {
    s.as_str().is_some_and(|s| !s.is_empty() && js::len16(s) <= 200 && s != "__proto__")
}

/// `cleanPrintObjects(raw)`: the choice as it may be kept with the part, or None (untrusted input).
pub fn clean_print_objects(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| jv::truthy(Some(r)) && r.is_object())?;
    let mut out = jv::obj(vec![]);
    let off = raw.get("off") == Some(&Value::Bool(true));
    if off {
        jv::set(&mut out, "off", Value::Bool(true));
    }
    if raw.get("one") == Some(&Value::Bool(true)) && !off {
        jv::set(&mut out, "one", Value::Bool(true));
    }
    let mut alone: Vec<String> = Vec::new();
    for x in jv::arr(raw.get("alone")).iter().filter(|x| good(x)) {
        let s = x.as_str().unwrap_or("").to_string();
        if !alone.contains(&s) {
            alone.push(s);
        }
    }
    alone.truncate(LIMIT);
    if !alone.is_empty() {
        alone.sort_by(|a, b| js::cmp16(a, b));
        jv::set(&mut out, "alone", jv::strs(&alone));
    }
    let mut into: Vec<(String, String)> = raw
        .get("into")
        .filter(|i| i.is_object())
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter(|(k, v)| good(&Value::String((*k).clone())) && good(v) && v.as_str() != Some(k.as_str()))
                .take(LIMIT)
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                .collect()
        })
        .unwrap_or_default();
    if !into.is_empty() {
        into.sort_by(|a, b| js::cmp16(&a.0, &b.0));
        let mut o = jv::obj(vec![]);
        for (k, v) in &into {
            jv::set(&mut o, k, v.clone().into());
        }
        jv::set(&mut out, "into", o);
    }
    out.as_object().is_some_and(|o| !o.is_empty()).then_some(out)
}

/// `applyChoice(groups, choice, ids)`: the groups with the choice made by hand. A body that is not in `ids` (deleted since) is left out
/// without a word; `ids` None = every host and part of `groups`.
pub fn apply_choice(groups: &[Value], choice: Option<&Value>, ids: Option<&[String]>) -> Vec<Value> {
    let c = clean_print_objects(choice).unwrap_or_else(|| jv::obj(vec![]));
    if jv::truthy(c.get("off")) {
        return Vec::new();
    }
    let known: Vec<String> = match ids {
        Some(i) => i.to_vec(),
        None => groups
            .iter()
            .flat_map(|g| std::iter::once(js::str_of(g.get("host"))).chain(jv::arr(g.get("parts")).iter().map(|p| js::str_of(Some(p)))))
            .collect(),
    };
    let (mut host_of, mut why): (Pairs, Pairs) = (Vec::new(), Vec::new());
    for g in groups {
        let host = js::string_of(g.get("host"));
        for id in jv::arr(g.get("parts")) {
            let id = js::string_of(Some(id));
            if known.contains(&id) && known.contains(&host) {
                put(&mut host_of, &id, &host);
                let w =
                    g.get("why").and_then(|w| w.get(&id)).filter(|w| jv::truthy(Some(w))).map_or("in".to_string(), |w| js::str_of(Some(w)));
                put(&mut why, &id, &w);
            }
        }
    }
    for id in jv::arr(c.get("alone")) {
        let id = js::str_of(Some(id));
        host_of.retain(|(k, _)| *k != id);
    }
    if let Some(into) = c.get("into").and_then(Value::as_object) {
        for (id, to) in into {
            let to = js::str_of(Some(to));
            if !known.contains(id) || !known.contains(&to) {
                continue;
            }
            let top = get(&host_of, &to).unwrap_or(&to).to_string();
            if top == *id {
                continue;
            }
            put(&mut host_of, id, &top);
            put(&mut why, id, "hand");
            for e in host_of.iter_mut() {
                if e.1 == *id {
                    e.1 = top.clone();
                }
            }
        }
    }
    collect(&host_of, &why)
}

/// A body coloured all over one colour (face or step colours) carries it as its own: a program that gives colours by part reads that one.
fn own_color(o: &Value) -> Value {
    let cols = jv::arr(o.get("triColors"));
    if cols.is_empty() {
        return o.clone();
    }
    let of = |c: &Value| {
        let v = if jv::truthy(Some(c)) { Some(c) } else { o.get("color").filter(|k| jv::truthy(Some(k))) };
        js::lower(&js::str_of(v))
    };
    let first = of(cols.first().unwrap_or(&Value::Null));
    if first.is_empty() || !cols.iter().all(|c| of(c) == first) {
        return o.clone();
    }
    let mut rest = o.clone();
    jv::del(&mut rest, "triColors");
    jv::set(&mut rest, "color", first.into());
    rest
}

/// `groupEntries(objects, groups)`: the list for export (`threeMf`): a plain object as it came, a group as `{ id, name, parts: [object] }`.
pub fn group_entries(objects: &[Value], groups: Option<&[Value]>) -> Vec<Value> {
    let groups = groups.unwrap_or(&[]);
    let objects: Vec<Value> = if groups.is_empty() { objects.to_vec() } else { objects.iter().map(own_color).collect() };
    let key = |o: &Value| js::string_of(o.get("id"));
    let mut at: Vec<(String, usize)> = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        match at.iter_mut().find(|(k, _)| *k == key(o)) {
            Some(e) => e.1 = i,
            None => at.push((key(o), i)),
        }
    }
    let taken: Vec<String> = groups.iter().flat_map(|g| jv::arr(g.get("parts")).iter().map(|p| js::string_of(Some(p)))).collect();
    let mut out = Vec::new();
    for o in objects.iter().filter(|o| !taken.contains(&key(o))) {
        let g = groups.iter().rev().find(|g| js::string_of(g.get("host")) == key(o));
        let parts: Vec<usize> = g
            .map(|g| {
                jv::arr(g.get("parts"))
                    .iter()
                    .filter_map(|id| at.iter().find(|(k, _)| *k == js::string_of(Some(id))).map(|(_, i)| *i))
                    .collect()
            })
            .unwrap_or_default();
        if parts.is_empty() {
            out.push(o.clone());
            continue;
        }
        let mut list = vec![o.clone()];
        list.extend(objects.iter().enumerate().filter(|(i, _)| parts.contains(i)).map(|(_, x)| x.clone()));
        let mut e = jv::obj(vec![]);
        if let Some(id) = o.get("id") {
            jv::set(&mut e, "id", id.clone());
        }
        if let Some(n) = o.get("name") {
            jv::set(&mut e, "name", n.clone());
        }
        jv::set(&mut e, "parts", Value::Array(list));
        out.push(e);
    }
    out
}

/// `autoGroups(objects)`: the groups of the objects of a 3MF (objects without an id are never grouped).
pub fn auto_groups(objects: &[Value]) -> Vec<Value> {
    let able: Vec<Body> =
        objects.iter().filter(|o| o.get("id").is_some() && !jv::arr(o.get("indices")).is_empty()).map(Body::from_value).collect();
    if able.len() > 1 { find_groups(&able, TOL) } else { Vec::new() }
}

/// `objectsMode(choice)`: 'setup' | 'each' | 'one'.
pub fn objects_mode(choice: Option<&Value>) -> &'static str {
    match clean_print_objects(choice) {
        Some(c) if jv::truthy(c.get("off")) => "each",
        Some(c) if jv::truthy(c.get("one")) => "one",
        _ => "setup",
    }
}

/// `oneEntry(objects, name)`: all of `objects` as the parts of one object, each with its own colour. One object stays as it is.
pub fn one_entry(objects: &[Value], name: &str) -> Vec<Value> {
    if objects.len() < 2 {
        return objects.to_vec();
    }
    vec![jv::obj(vec![("name", name.into()), ("parts", Value::Array(objects.iter().map(own_color).collect()))])]
}

/// `autoEntries(objects, choice, name)`: the list by the choice: as set up (findGroups + applyChoice + groupEntries), each object on its
/// own, or all of them as the parts of one object called `name`.
pub fn auto_entries(objects: &[Value], choice: Option<&Value>, name: &str) -> Vec<Value> {
    let mode = objects_mode(choice);
    if objects.len() < 2 || mode == "each" {
        return objects.to_vec();
    }
    if mode == "one" {
        return one_entry(objects, name);
    }
    let ids: Vec<String> = objects.iter().filter(|o| o.get("id").is_some()).map(|o| js::string_of(o.get("id"))).collect();
    group_entries(objects, Some(&apply_choice(&auto_groups(objects), choice, Some(&ids))))
}

/// `modeEntries(objects, choice, name)`: `autoEntries`, but 'setup' leaves the list as it is.
pub fn mode_entries(objects: &[Value], choice: Option<&Value>, name: &str) -> Vec<Value> {
    if objects_mode(choice) == "setup" { objects.to_vec() } else { auto_entries(objects, choice, name) }
}

/// `withObjectsMode(part, mode)`: the part with the choice asked for on a command line or by an assistant (the part itself is not changed).
pub fn with_objects_mode(part: Option<&Value>, mode: &str) -> Value {
    let mut rest = clean_print_objects(part.and_then(|p| p.get("printObjects"))).unwrap_or_else(|| jv::obj(vec![]));
    jv::del(&mut rest, "off");
    jv::del(&mut rest, "one");
    match mode {
        "each" => jv::set(&mut rest, "off", Value::Bool(true)),
        "one" => jv::set(&mut rest, "one", Value::Bool(true)),
        _ => {}
    }
    let mut out = part.cloned().filter(|p| p.is_object()).unwrap_or_else(|| jv::obj(vec![]));
    jv::set(&mut out, "printObjects", rest);
    out
}
