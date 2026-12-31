//! partlink/index.js — cc-partlink: the link between a BIM element and a part (the package BimCraft sends, the update PartCraft
//! or ModelCraft sends back, the state of each link, and where they wait). Host-free. Ported from
//! `modelcraft-0.17.0/app/partlink/index.js` (the same file in BimCraft and PartCraft). Errors are `partlink.err.*` codes
//! ([`PartLinkError`]) as in the JavaScript; the apps word them.
//!
//! Not ported (needs a browser): `idbStore` (IndexedDB) and `openChannel` (BroadcastChannel); `memoryStore` is
//! [`MemoryStore`] behind the [`Store`] trait, so `takeUpdates` runs on any store.
//! `LinkBook::list` orders by `updatedAt` by byte order of the text (the JavaScript's `localeCompare` agrees for the
//! fixed-width ISO times the apps write).

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::js;

pub const FORMAT: &str = "cadcraft-part-link";
pub const UPDATE_FORMAT: &str = "cadcraft-part-link-update";
pub const VERSION: f64 = 1.0;
pub const STATES: [&str; 4] = ["sent", "changed", "accepted", "rejected"];
pub const TRIANGLES: f64 = 600000.0;
pub const CONTEXT_TRIANGLES: f64 = 400000.0;
pub const CONTEXT_MESHES: usize = 400;
pub const TEXT: usize = 200;
pub const BYTES: usize = 64 * 1024 * 1024;
pub const PSET: &str = "CadCraft_PartLink";
pub const QUERY: &str = "partlink";
pub const SOLID_STEPS: usize = 64;
pub const SOLID_POINTS: usize = 4096;
pub const SOLID_LOOPS: usize = 64;
pub const SOLID_SIZE: f64 = 1e7;
pub const SOLID_OPS: [&str; 3] = ["base", "add", "cut"];

/// `PartLinkError(code, vars)`.
#[derive(Clone, Debug, PartialEq)]
pub struct PartLinkError {
    pub code: String,
    pub vars: Value,
}

type R<T> = Result<T, PartLinkError>;

fn fail<T>(code: &str) -> R<T> {
    Err(PartLinkError { code: code.to_string(), vars: json!({}) })
}
fn fail_vars<T>(code: &str, vars: Value) -> R<T> {
    Err(PartLinkError { code: code.to_string(), vars })
}

pub type M4 = [f64; 16];
pub const IDENT: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// An indexed mesh: flat positions (x y z …) and triangle indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
}

fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}

// ---------------------------------------------------------------- 4 x 4 (column-major)
pub fn mmul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
        }
    }
    o
}

/// The inverse, `None` for a singular matrix (`!det`, so also a NaN determinant).
pub fn minv(a: &M4) -> Option<M4> {
    let mut o = [0.0; 16];
    o[0] = a[5] * a[10] * a[15] - a[5] * a[11] * a[14] - a[9] * a[6] * a[15] + a[9] * a[7] * a[14] + a[13] * a[6] * a[11]
        - a[13] * a[7] * a[10];
    o[4] = -a[4] * a[10] * a[15] + a[4] * a[11] * a[14] + a[8] * a[6] * a[15] - a[8] * a[7] * a[14] - a[12] * a[6] * a[11]
        + a[12] * a[7] * a[10];
    o[8] =
        a[4] * a[9] * a[15] - a[4] * a[11] * a[13] - a[8] * a[5] * a[15] + a[8] * a[7] * a[13] + a[12] * a[5] * a[11] - a[12] * a[7] * a[9];
    o[12] = -a[4] * a[9] * a[14] + a[4] * a[10] * a[13] + a[8] * a[5] * a[14] - a[8] * a[6] * a[13] - a[12] * a[5] * a[10]
        + a[12] * a[6] * a[9];
    o[1] = -a[1] * a[10] * a[15] + a[1] * a[11] * a[14] + a[9] * a[2] * a[15] - a[9] * a[3] * a[14] - a[13] * a[2] * a[11]
        + a[13] * a[3] * a[10];
    o[5] = a[0] * a[10] * a[15] - a[0] * a[11] * a[14] - a[8] * a[2] * a[15] + a[8] * a[3] * a[14] + a[12] * a[2] * a[11]
        - a[12] * a[3] * a[10];
    o[9] = -a[0] * a[9] * a[15] + a[0] * a[11] * a[13] + a[8] * a[1] * a[15] - a[8] * a[3] * a[13] - a[12] * a[1] * a[11]
        + a[12] * a[3] * a[9];
    o[13] =
        a[0] * a[9] * a[14] - a[0] * a[10] * a[13] - a[8] * a[1] * a[14] + a[8] * a[2] * a[13] + a[12] * a[1] * a[10] - a[12] * a[2] * a[9];
    o[2] =
        a[1] * a[6] * a[15] - a[1] * a[7] * a[14] - a[5] * a[2] * a[15] + a[5] * a[3] * a[14] + a[13] * a[2] * a[7] - a[13] * a[3] * a[6];
    o[6] =
        -a[0] * a[6] * a[15] + a[0] * a[7] * a[14] + a[4] * a[2] * a[15] - a[4] * a[3] * a[14] - a[12] * a[2] * a[7] + a[12] * a[3] * a[6];
    o[10] =
        a[0] * a[5] * a[15] - a[0] * a[7] * a[13] - a[4] * a[1] * a[15] + a[4] * a[3] * a[13] + a[12] * a[1] * a[7] - a[12] * a[3] * a[5];
    o[14] =
        -a[0] * a[5] * a[14] + a[0] * a[6] * a[13] + a[4] * a[1] * a[14] - a[4] * a[2] * a[13] - a[12] * a[1] * a[6] + a[12] * a[2] * a[5];
    o[3] = -a[1] * a[6] * a[11] + a[1] * a[7] * a[10] + a[5] * a[2] * a[11] - a[5] * a[3] * a[10] - a[9] * a[2] * a[7] + a[9] * a[3] * a[6];
    o[7] = a[0] * a[6] * a[11] - a[0] * a[7] * a[10] - a[4] * a[2] * a[11] + a[4] * a[3] * a[10] + a[8] * a[2] * a[7] - a[8] * a[3] * a[6];
    o[11] = -a[0] * a[5] * a[11] + a[0] * a[7] * a[9] + a[4] * a[1] * a[11] - a[4] * a[3] * a[9] - a[8] * a[1] * a[7] + a[8] * a[3] * a[5];
    o[15] = a[0] * a[5] * a[10] - a[0] * a[6] * a[9] - a[4] * a[1] * a[10] + a[4] * a[2] * a[9] + a[8] * a[1] * a[6] - a[8] * a[2] * a[5];
    let det = a[0] * o[0] + a[1] * o[4] + a[2] * o[8] + a[3] * o[12];
    if !js::truthy(det) {
        return None;
    }
    for v in &mut o {
        *v /= det;
    }
    Some(o)
}

/// `isM(m)`: a 16-number finite array.
pub fn is_m(m: &[f64]) -> bool {
    m.len() == 16 && m.iter().all(|v| v.is_finite())
}

fn m4(m: &[f64]) -> M4 {
    let mut o = [0.0; 16];
    for (d, s) in o.iter_mut().zip(m) {
        *d = *s;
    }
    o
}

/// The matrix that takes points to the element's frame: inverse(placement), after `pre` when given.
pub fn to_local_matrix(placement_mm: &[f64], pre: Option<&M4>) -> R<M4> {
    if !is_m(placement_mm) {
        return fail("partlink.err.placement");
    }
    let Some(inv) = minv(&m4(placement_mm)) else {
        return fail("partlink.err.placement");
    };
    Ok(match pre {
        Some(p) => mmul(&inv, p),
        None => inv,
    })
}

/// The matrix that takes the element's frame back to the same `pre` frame (the inverse of `to_local_matrix`).
pub fn from_local_matrix(placement_mm: &[f64], pre: Option<&M4>) -> R<M4> {
    let m = to_local_matrix(placement_mm, pre)?;
    Ok(minv(&m).unwrap_or([f64::NAN; 16]))
}

// ---------------------------------------------------------------- meshes
fn xform(m: &M4, x: f64, y: f64, z: f64) -> [f64; 3] {
    [m[0] * x + m[4] * y + m[8] * z + m[12], m[1] * x + m[5] * y + m[9] * z + m[13], m[2] * x + m[6] * y + m[10] * z + m[14]]
}

/// `localMesh(tris, M, { tol })`: weld triangle corners through `M` into an indexed mesh (a collapsed triangle is dropped).
pub fn local_mesh(tris: &[f64], mm: Option<&M4>, tol: f64) -> R<Mesh> {
    let n = tris.len() / 9;
    if n * 9 != tris.len() {
        return fail("partlink.err.mesh");
    }
    if n as f64 > TRIANGLES {
        return fail_vars("partlink.err.toobig", json!({ "n": n, "max": TRIANGLES }));
    }
    let mut key: HashMap<[u64; 3], u32> = HashMap::new();
    let (mut pos, mut idx): (Vec<f64>, Vec<u32>) = (Vec::new(), Vec::new());
    let inv = 1.0 / tol;
    for t in 0..n {
        let mut c = [0u32; 3];
        for (k, slot) in c.iter_mut().enumerate() {
            let (mut x, mut y, mut z) = (at(tris, t * 9 + k * 3), at(tris, t * 9 + k * 3 + 1), at(tris, t * 9 + k * 3 + 2));
            if let Some(m) = mm {
                let [a, b, d] = xform(m, x, y, z);
                x = a;
                y = b;
                z = d;
            }
            if !(x + y + z).is_finite() {
                return fail("partlink.err.mesh");
            }
            let kk = [js::round(x * inv) + 0.0, js::round(y * inv) + 0.0, js::round(z * inv) + 0.0].map(f64::to_bits);
            let next = u32::try_from(pos.len() / 3).unwrap_or(u32::MAX);
            let i = *key.entry(kk).or_insert_with(|| {
                pos.extend([x, y, z]);
                next
            });
            *slot = i;
        }
        if c[0] != c[1] && c[1] != c[2] && c[0] != c[2] {
            idx.extend(c);
        }
    }
    Ok(Mesh { positions: pos, indices: idx })
}

/// `mapMesh(mesh, M)`: a mesh through a 4 x 4 (new arrays).
pub fn map_mesh(mesh: &Mesh, m: &M4) -> Mesh {
    let mut p = vec![0.0; mesh.positions.len()];
    let mut i = 0;
    while i + 2 < p.len() {
        let [a, b, c] = xform(m, at(&mesh.positions, i), at(&mesh.positions, i + 1), at(&mesh.positions, i + 2));
        p[i] = a;
        p[i + 1] = b;
        p[i + 2] = c;
        i += 3;
    }
    Mesh { positions: p, indices: mesh.indices.clone() }
}

/// What `meshStats` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshStats {
    pub triangles: usize,
    pub vertices: f64,
    pub box_: [f64; 6],
    pub volume: f64,
    pub area: f64,
    pub closed: bool,
}

/// Counts, box, enclosed volume (signed), area, and whether every edge is shared by exactly two triangles.
pub fn mesh_stats(mesh: &Mesh) -> MeshStats {
    let (p, ix) = (&mesh.positions, &mesh.indices);
    let n = ix.len() / 3;
    let mut bx = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut i = 0;
    while i < p.len() {
        for k in 0..3 {
            let v = at(p, i + k);
            if v < bx[k] {
                bx[k] = v;
            }
            if v > bx[k + 3] {
                bx[k + 3] = v;
            }
        }
        i += 3;
    }
    let (mut vol, mut area) = (0.0, 0.0);
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    let ixg = |j: usize| ix.get(j).copied().unwrap_or(u32::MAX);
    let pg = |v: u32, o: usize| at(p, (v as usize).saturating_mul(3).saturating_add(o));
    for t in 0..n {
        let (ia, ib, ic) = (ixg(t * 3), ixg(t * 3 + 1), ixg(t * 3 + 2));
        let (ax, ay, az) = (pg(ia, 0), pg(ia, 1), pg(ia, 2));
        let (bx2, by, bz) = (pg(ib, 0), pg(ib, 1), pg(ib, 2));
        let (cx, cy, cz) = (pg(ic, 0), pg(ic, 1), pg(ic, 2));
        vol += (ax * (by * cz - bz * cy) - ay * (bx2 * cz - bz * cx) + az * (bx2 * cy - by * cx)) / 6.0;
        let (ux, uy, uz, vx, vy, vz) = (bx2 - ax, by - ay, bz - az, cx - ax, cy - ay, cz - az);
        area += 0.5 * js::hypot3(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        for (a, b) in [(ia, ib), (ib, ic), (ic, ia)] {
            let k = if a < b { (a, b) } else { (b, a) };
            *edges.entry(k).or_insert(0) += 1;
        }
    }
    let closed = n > 0 && edges.values().all(|c| *c == 2);
    MeshStats { triangles: n, vertices: (p.len() as f64) / 3.0, box_: if n > 0 { bx } else { [0.0; 6] }, volume: vol, area, closed }
}

fn fnv(h: u32, x: u32) -> u32 {
    (h ^ x).wrapping_mul(16777619)
}

/// `x | 0` (ToInt32) of a finite or non-finite number.
fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (m as u64 as u32) as i32
}

/// A hash of the SHAPE: the same triangles in any order, from any vertex, hash alike (corners quantised to `q`; the
/// JavaScript's default is 0.01 mm). 16 hex digits.
pub fn mesh_hash(mesh: &Mesh, q: f64) -> String {
    let inv = 1.0 / q;
    let nv = mesh.positions.len() / 3;
    let mut vh = vec![0u32; nv];
    for (i, slot) in vh.iter_mut().enumerate() {
        let mut h: u32 = 2166136261;
        for k in 0..3 {
            let v = to_int32(js::round(at(&mesh.positions, i * 3 + k) * inv)) as u32;
            h = fnv(h, v & 0xffff);
            h = fnv(h, (v >> 16) & 0xffff);
        }
        *slot = h;
    }
    let (mut s1, mut s2, mut x1) = (0u32, 0u32, 0u32);
    let g = |i: u32| vh.get(i as usize).copied().unwrap_or(0);
    let mut t = 0;
    while t + 2 < mesh.indices.len() {
        let mut a = [g(at_u(&mesh.indices, t)), g(at_u(&mesh.indices, t + 1)), g(at_u(&mesh.indices, t + 2))];
        a.sort_unstable();
        let mut h: u32 = 2166136261;
        for v in a {
            h = fnv(h, v & 0xffff);
            h = fnv(h, v >> 16);
        }
        s1 = s1.wrapping_add(h);
        s2 = s2.wrapping_add(h.wrapping_mul(2654435761));
        x1 ^= h;
        t += 3;
    }
    format!("{:08x}{:08x}", s1, s2 ^ x1)
}

fn at_u(v: &[u32], i: usize) -> u32 {
    v.get(i).copied().unwrap_or(0)
}

/// What `compareMeshes` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshCompare {
    pub same: bool,
    pub triangles: (usize, usize),
    pub volume_before: f64,
    pub volume_after: f64,
    pub volume_change: f64,
    pub volume_pct: Option<f64>,
    pub size_before: [f64; 3],
    pub size_after: [f64; 3],
    pub box_before: [f64; 6],
    pub box_after: [f64; 6],
    pub moved: [f64; 6],
    pub closed: (bool, bool),
}

/// What changed between two meshes of the same element (frames equal; the JavaScript's default `tol` is 0.01).
pub fn compare_meshes(a: &Mesh, b: &Mesh, tol: f64) -> MeshCompare {
    let (sa, sb) = (mesh_stats(a), mesh_stats(b));
    let mut moved = [0.0; 6];
    for (i, m) in moved.iter_mut().enumerate() {
        *m = sb.box_[i] - sa.box_[i];
    }
    let same = mesh_hash(a, 0.01) == mesh_hash(b, 0.01) && moved.iter().all(|d| d.abs() <= tol);
    let dims = |s: &MeshStats| [s.box_[3] - s.box_[0], s.box_[4] - s.box_[1], s.box_[5] - s.box_[2]];
    MeshCompare {
        same,
        triangles: (sa.triangles, sb.triangles),
        volume_before: sa.volume,
        volume_after: sb.volume,
        volume_change: sb.volume - sa.volume,
        volume_pct: if js::truthy(sa.volume) { Some((sb.volume - sa.volume) / sa.volume.abs() * 100.0) } else { None },
        size_before: dims(&sa),
        size_after: dims(&sb),
        box_before: sa.box_,
        box_after: sb.box_,
        moved,
        closed: (sa.closed, sb.closed),
    }
}

// ---------------------------------------------------------------- base64 meshes
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn b64(bytes: &[u8]) -> String {
    let mut s = String::new();
    let ch = |n: u32, sh: u32| char::from(B64.get(((n >> sh) & 63) as usize).copied().unwrap_or(b'A'));
    let mut i = 0;
    while i < bytes.len() {
        let g = |o: usize| u32::from(bytes.get(i + o).copied().unwrap_or(0));
        let n = (g(0) << 16) | (g(1) << 8) | g(2);
        s.push(ch(n, 18));
        s.push(ch(n, 12));
        s.push(if i + 1 < bytes.len() { ch(n, 6) } else { '=' });
        s.push(if i + 2 < bytes.len() { ch(n, 0) } else { '=' });
        i += 3;
    }
    s
}

fn unb64(v: Option<&Value>) -> R<Vec<u8>> {
    let Some(s) = v.and_then(Value::as_str) else {
        return fail("partlink.err.mesh");
    };
    let b = s.as_bytes();
    if b.len() % 4 != 0 || b.iter().any(|c| !(c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/' || *c == b'=')) {
        return fail("partlink.err.mesh");
    }
    let pad = if s.ends_with("==") {
        2
    } else if s.ends_with('=') {
        1
    } else {
        0
    };
    let total = (b.len() / 4) * 3 - pad;
    let mut out = Vec::with_capacity(total);
    let val = |c: u8| -> u32 { B64.iter().position(|x| *x == c).map_or(0, |p| p as u32) };
    for q in b.chunks(4) {
        let g = |i: usize| val(q.get(i).copied().unwrap_or(b'A'));
        let n = (g(0) << 18) | (g(1) << 12) | (g(2) << 6) | g(3);
        for sh in [16, 8, 0] {
            if out.len() < total {
                out.push(((n >> sh) & 255) as u8);
            }
        }
    }
    Ok(out)
}

/// `encodeMesh(mesh, { f32 })`: `{ nv, nt, f, v, i }` with base64 of float64 (or float32) and uint32 little-endian.
pub fn encode_mesh(mesh: &Mesh, f32s: bool) -> Value {
    let mut v: Vec<u8> = Vec::new();
    for x in &mesh.positions {
        if f32s {
            v.extend((*x as f32).to_le_bytes());
        } else {
            v.extend(x.to_le_bytes());
        }
    }
    let mut i: Vec<u8> = Vec::new();
    for x in &mesh.indices {
        i.extend(x.to_le_bytes());
    }
    json!({ "nv": mesh.positions.len() / 3, "nt": mesh.indices.len() / 3, "f": if f32s { 32 } else { 64 }, "v": b64(&v), "i": b64(&i) })
}

/// A JSON number that is an integer (`Number.isInteger`).
fn int_of(v: Option<&Value>) -> Option<f64> {
    let x = v?.as_f64()?;
    (x.is_finite() && x.fract() == 0.0).then_some(x)
}

/// `decodeMesh(m, { maxTriangles })`.
pub fn decode_mesh(m: Option<&Value>, max_triangles: f64) -> R<Mesh> {
    let Some(obj) = m.filter(|v| v.is_object()) else {
        return fail("partlink.err.mesh");
    };
    let (Some(nv), Some(nt)) = (int_of(obj.get("nv")), int_of(obj.get("nt"))) else {
        return fail("partlink.err.mesh");
    };
    let f = obj.get("f").and_then(Value::as_f64);
    if nv < 0.0 || nt < 0.0 || (f != Some(32.0) && f != Some(64.0)) {
        return fail("partlink.err.mesh");
    }
    if nt > max_triangles {
        return fail_vars("partlink.err.toobig", json!({ "n": nt, "max": max_triangles }));
    }
    let vb = unb64(obj.get("v"))?;
    let ib = unb64(obj.get("i"))?;
    let w: usize = if f == Some(32.0) { 4 } else { 8 };
    if vb.len() as f64 != nv * 3.0 * w as f64 || ib.len() as f64 != nt * 12.0 {
        return fail("partlink.err.mesh");
    }
    let mut positions = Vec::with_capacity(vb.len() / w);
    for c in vb.chunks_exact(w) {
        let x = if w == 4 {
            let mut a = [0u8; 4];
            a.copy_from_slice(c);
            f64::from(f32::from_le_bytes(a))
        } else {
            let mut a = [0u8; 8];
            a.copy_from_slice(c);
            f64::from_le_bytes(a)
        };
        if !x.is_finite() {
            return fail("partlink.err.mesh");
        }
        positions.push(x);
    }
    let mut indices = Vec::with_capacity(ib.len() / 4);
    for a in ib.as_chunks::<4>().0 {
        let i = u32::from_le_bytes(*a);
        if f64::from(i) >= nv {
            return fail("partlink.err.mesh");
        }
        indices.push(i);
    }
    Ok(Mesh { positions, indices })
}

// ---------------------------------------------------------------- neighbours (the BIM context)
fn box_gap(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    let d = |k: usize| js::max(js::max(a[k] - b[k + 3], b[k] - a[k + 3]), 0.0);
    js::hypot3(d(0), d(1), d(2))
}

/// An element around the target: its box (same frame as the target's box) and its triangles or mesh.
#[derive(Clone, Debug, Default)]
pub struct ContextElement {
    pub id: String,
    pub name: String,
    pub cls: String,
    pub box_: [f64; 6],
    pub tris: Option<Vec<f64>>,
    pub mesh: Option<Mesh>,
}

/// One neighbour as a mesh in the target's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextMesh {
    pub id: String,
    pub name: String,
    pub cls: String,
    pub mesh: Mesh,
}

/// The options of `contextMeshes` (the JavaScript's defaults in `Default`).
pub struct ContextOpts<'a> {
    pub radius: f64,
    pub budget: f64,
    pub max: usize,
    pub to_local: Option<M4>,
    pub skip: Option<&'a dyn Fn(&ContextElement) -> bool>,
}

impl Default for ContextOpts<'_> {
    fn default() -> Self {
        ContextOpts { radius: 3000.0, budget: CONTEXT_TRIANGLES, max: CONTEXT_MESHES, to_local: None, skip: None }
    }
}

/// What `contextMeshes` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    pub meshes: Vec<ContextMesh>,
    pub omitted: usize,
    pub outside: usize,
    pub triangles: f64,
}

/// The elements around the target within `radius` of its box, nearest first, until `budget` triangles are spent.
pub fn context_meshes(elements: &[ContextElement], target_box: &[f64; 6], o: &ContextOpts) -> R<Context> {
    let mut near: Vec<(&ContextElement, f64)> = Vec::new();
    for e in elements {
        if let Some(s) = o.skip {
            if s(e) {
                continue;
            }
        }
        let d = box_gap(target_box, &e.box_);
        if d <= o.radius {
            near.push((e, d));
        }
    }
    near.sort_by(|a, b| js::order(a.1 - b.1));
    let (mut meshes, mut spent, mut omitted) = (Vec::new(), 0.0, 0usize);
    for (e, _) in &near {
        let nt = match (&e.mesh, &e.tris) {
            (Some(m), _) => (m.indices.len() as f64) / 3.0,
            (None, Some(t)) => (t.len() / 9) as f64,
            (None, None) => return fail("partlink.err.mesh"),
        };
        if meshes.len() >= o.max || spent + nt > o.budget {
            omitted += 1;
            continue;
        }
        let m = match (&e.mesh, &e.tris) {
            (Some(m), _) => match &o.to_local {
                Some(t) => map_mesh(m, t),
                None => m.clone(),
            },
            (None, Some(t)) => local_mesh(t, o.to_local.as_ref(), 0.001)?,
            (None, None) => return fail("partlink.err.mesh"),
        };
        if m.indices.is_empty() {
            continue;
        }
        spent += (m.indices.len() as f64) / 3.0;
        meshes.push(ContextMesh { id: e.id.clone(), name: js::slice16(&e.name, TEXT), cls: js::slice16(&e.cls, 64), mesh: m });
    }
    Ok(Context { meshes, omitted, outside: elements.len() - near.len(), triangles: spent })
}

// ---------------------------------------------------------------- solids
fn num_of(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}
fn v3_of(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([num_of(a.first()?)?, num_of(a.get(1)?)?, num_of(a.get(2)?)?])
}
fn vlen(v: [f64; 3]) -> f64 {
    js::hypot3(v[0], v[1], v[2])
}
fn vcross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn vdot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn ring_of(l: Option<&Value>, max: usize) -> Option<Vec<[f64; 2]>> {
    let a = l?.as_array()?;
    if a.len() < 3 || a.len() > max {
        return None;
    }
    let mut out = Vec::with_capacity(a.len());
    for q in a {
        let q = q.as_array()?;
        if q.len() != 2 {
            return None;
        }
        let (x, y) = (num_of(q.first()?)?, num_of(q.get(1)?)?);
        if !(x.abs() < SOLID_SIZE && y.abs() < SOLID_SIZE) {
            return None;
        }
        out.push([x, y]);
    }
    Some(out)
}
fn ring_area(l: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for (i, p) in l.iter().enumerate() {
        let q = l.get((i + 1) % l.len()).copied().unwrap_or(*p);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

/// The profile of a prism: a circle, or an outline with holes.
#[derive(Clone, Debug, PartialEq)]
pub enum Profile {
    Circle { c: [f64; 2], r: f64 },
    Outline { outer: Vec<[f64; 2]>, holes: Vec<Vec<[f64; 2]>> },
}

/// A prism in the element's frame (mm, Z up): the profile in the plane (origin; x, y) extruded along n by depth.
#[derive(Clone, Debug, PartialEq)]
pub struct Prism {
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub n: [f64; 3],
    pub depth: f64,
    pub profile: Profile,
}

impl Prism {
    /// The JSON form (`{ origin, x, y, n, depth, circle | outer, holes }`).
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("origin".into(), json!(self.origin));
        m.insert("x".into(), json!(self.x));
        m.insert("y".into(), json!(self.y));
        m.insert("n".into(), json!(self.n));
        m.insert("depth".into(), json!(self.depth));
        match &self.profile {
            Profile::Circle { c, r } => {
                m.insert("circle".into(), json!({ "c": c, "r": r }));
            }
            Profile::Outline { outer, holes } => {
                m.insert("outer".into(), json!(outer));
                m.insert("holes".into(), json!(holes));
            }
        }
        Value::Object(m)
    }
}

/// JavaScript truthiness of a JSON value.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(js::truthy),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `cleanPrism(p)`: a clean copy of an untrusted prism, or `None`.
pub fn clean_prism(p: &Value) -> Option<Prism> {
    let o = p.as_object()?;
    let (origin, x0, n0) = (v3_of(o.get("origin"))?, v3_of(o.get("x"))?, v3_of(o.get("n"))?);
    let (lx, ln) = (vlen(x0), vlen(n0));
    if (lx - 1.0).abs() > 1e-6 || (ln - 1.0).abs() > 1e-6 || vdot(x0, n0).abs() > 1e-6 {
        return None;
    }
    let depth = o.get("depth").and_then(num_of);
    let depth_ok = depth.is_some_and(|d| d > 1e-6 && d < SOLID_SIZE);
    if !depth_ok || origin.iter().any(|v| v.abs() > SOLID_SIZE) {
        return None;
    }
    let x = x0.map(|v| v / lx);
    let n = n0.map(|v| v / ln);
    let y = vcross(n, x);
    let depth = depth?;
    if truthy(o.get("circle")) {
        let c = o.get("circle")?.as_object()?;
        let cc = c.get("c")?.as_array()?;
        if cc.len() != 2 {
            return None;
        }
        let (c0, c1) = (num_of(cc.first()?)?, num_of(cc.get(1)?)?);
        let r = c.get("r").and_then(num_of)?;
        if !(r > 1e-6 && r < SOLID_SIZE) {
            return None;
        }
        return Some(Prism { origin, x, y, n, depth, profile: Profile::Circle { c: [c0, c1], r } });
    }
    let holes_v: Vec<Value> = match o.get("holes") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let outer = ring_of(o.get("outer"), SOLID_POINTS)?;
    if holes_v.len() > SOLID_LOOPS {
        return None;
    }
    let mut holes = Vec::new();
    for h in &holes_v {
        holes.push(ring_of(Some(h), SOLID_POINTS)?);
    }
    if outer.len() + holes.iter().map(Vec::len).sum::<usize>() > SOLID_POINTS {
        return None;
    }
    if !(ring_area(&outer).abs() > 1e-9) {
        return None;
    }
    let ccw = |mut l: Vec<[f64; 2]>, want: bool| {
        if (ring_area(&l) > 0.0) == want {
            l
        } else {
            l.reverse();
            l
        }
    };
    Some(Prism {
        origin,
        x,
        y,
        n,
        depth,
        profile: Profile::Outline { outer: ccw(outer, true), holes: holes.into_iter().map(|h| ccw(h, false)).collect() },
    })
}

/// `mapPrism(p, f)`: a prism through a rotation `f` on 3-vectors (the profile is unchanged), cleaned again.
pub fn map_prism(p: &Prism, f: &dyn Fn([f64; 3]) -> [f64; 3]) -> Option<Prism> {
    let mut j = p.to_json();
    if let Value::Object(m) = &mut j {
        m.insert("origin".into(), json!(f(p.origin)));
        m.insert("x".into(), json!(f(p.x)));
        m.insert("n".into(), json!(f(p.n)));
        m.remove("y");
    }
    clean_prism(&j)
}

/// A body as IFC solids: a `csg` list, the first step the base.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub steps: Vec<(String, Prism)>,
}

impl Solid {
    pub fn to_json(&self) -> Value {
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|(op, p)| {
                let mut m = Map::new();
                m.insert("op".into(), json!(op));
                if let Value::Object(pm) = p.to_json() {
                    m.extend(pm);
                }
                Value::Object(m)
            })
            .collect();
        json!({ "kind": "csg", "steps": steps })
    }
}

/// `cleanSolid(s)`.
pub fn clean_solid(s: &Value) -> Option<Solid> {
    let o = s.as_object()?;
    if o.get("kind").and_then(Value::as_str) != Some("csg") {
        return None;
    }
    let st = o.get("steps")?.as_array()?;
    if st.is_empty() || st.len() > SOLID_STEPS {
        return None;
    }
    let mut steps = Vec::new();
    let mut pts = 0usize;
    for (i, step) in st.iter().enumerate() {
        let so = step.as_object()?;
        let op = so.get("op").and_then(Value::as_str);
        if (i == 0) != (op == Some("base")) || !op.is_some_and(|x| SOLID_OPS.contains(&x)) {
            return None;
        }
        let p = clean_prism(step)?;
        pts += match &p.profile {
            Profile::Circle { .. } => 1,
            Profile::Outline { outer, holes } => outer.len() + holes.iter().map(Vec::len).sum::<usize>(),
        };
        if pts > SOLID_POINTS * 4 {
            return None;
        }
        steps.push((op.unwrap_or_default().to_string(), p));
    }
    Some(Solid { steps })
}

// ---------------------------------------------------------------- the package BimCraft sends
/// `String(v ?? '')` of a JSON value.
fn js_string(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.as_f64().map_or_else(|| n.to_string(), js::num_str),
        Some(Value::Array(a)) => {
            a.iter().map(|x| if x.is_null() { String::new() } else { js_string(Some(x)) }).collect::<Vec<_>>().join(",")
        }
        Some(Value::Object(_)) => "[object Object]".to_string(),
    }
}

/// `text(v, n)`: a string with control characters turned into spaces, cut to `n` UTF-16 units.
pub fn text(v: Option<&Value>, n: usize) -> String {
    let s: String = js_string(v).chars().map(|c| if (c as u32) < 0x20 || c == '\u{7f}' { ' ' } else { c }).collect();
    js::slice16(&s, n)
}

/// `Number(v)` of a JSON value.
fn to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js::str_num(s),
        Some(Value::Array(a)) => match a.as_slice() {
            [] => 0.0,
            [x] => to_number(Some(x)),
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}

/// `Math.max(0, Math.round(x) || 0)` for a JSON value.
fn count_of(v: Option<&Value>) -> f64 {
    js::max(0.0, js::or(js::round(to_number(v)), 0.0))
}

/// `isLinkId(s)`: 8 to 64 characters of `A-Za-z0-9_-`.
pub fn is_link_id(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// `newLinkId(rand)`: a fresh link id from 12 random bytes (the caller supplies them).
pub fn new_link_id(bytes: &[u8]) -> String {
    b64(bytes).replace('+', "-").replace('/', "_").trim_end_matches('=').to_string()
}

fn is_m_value(v: Option<&Value>) -> Option<Vec<f64>> {
    let a = v?.as_array()?;
    let nums: Option<Vec<f64>> = a.iter().map(num_of).collect();
    nums.filter(|n| n.len() == 16)
}

fn number_list(v: Option<&Value>) -> Option<Vec<f64>> {
    v?.as_array().map(|a| a.iter().map(|x| to_number(Some(x))).collect())
}

/// The arguments of `makePackage` (`now` is the sent-at time text).
pub struct PackageArgs<'a> {
    pub link: &'a str,
    pub source: &'a Value,
    pub mesh: &'a Mesh,
    pub context: &'a [ContextMesh],
    pub omitted: f64,
    pub prism: Option<&'a Value>,
    pub rev: f64,
    pub now: &'a str,
}

/// `makePackage(...)`: the JSON-safe package (meshes as base64).
pub fn make_package(a: &PackageArgs) -> R<Value> {
    if !is_link_id(a.link) {
        return fail("partlink.err.link");
    }
    let Some(src) = a.source.as_object().filter(|_| !text(a.source.get("globalId"), TEXT).is_empty()) else {
        return fail("partlink.err.source");
    };
    let Some(placement) = is_m_value(src.get("placement")) else {
        return fail("partlink.err.placement");
    };
    let s = mesh_stats(a.mesh);
    if s.triangles == 0 {
        return fail("partlink.err.empty");
    }
    let app = if truthy(src.get("app")) { text(src.get("app"), 40) } else { "BimCraft".to_string() };
    let mut geometry = json!({ "mesh": encode_mesh(a.mesh, false), "hash": mesh_hash(a.mesh, 0.01), "volume": s.volume, "closed": s.closed, "box": s.box_ });
    if let Some(p) = a.prism.and_then(clean_prism) {
        geometry["prism"] = p.to_json();
    }
    let ctx: Vec<Value> = a
        .context
        .iter()
        .take(CONTEXT_MESHES)
        .map(|c| json!({ "id": text(Some(&json!(c.id)), 64), "name": text(Some(&json!(c.name)), TEXT), "cls": text(Some(&json!(c.cls)), 64), "mesh": encode_mesh(&c.mesh, true) }))
        .collect();
    let mut out = json!({ "format": FORMAT, "version": VERSION, "link": a.link, "sentAt": a.now });
    if a.rev.fract() == 0.0 && a.rev > 0.0 {
        out["rev"] = json!(a.rev);
    }
    out["source"] = json!({
        "app": app, "file": text(src.get("file"), TEXT), "globalId": text(src.get("globalId"), 64), "ifcClass": text(src.get("ifcClass"), 64),
        "name": text(src.get("name"), TEXT), "typeName": text(src.get("typeName"), TEXT), "storey": text(src.get("storey"), TEXT),
        "placement": placement, "unit": "mm" });
    out["geometry"] = geometry;
    out["context"] = json!({ "omitted": js::max(0.0, js::or(js::round(a.omitted), 0.0)), "meshes": ctx });
    Ok(out)
}

/// The source of a read package.
#[derive(Clone, Debug, PartialEq)]
pub struct PackageSource {
    pub app: String,
    pub file: String,
    pub global_id: String,
    pub ifc_class: String,
    pub name: String,
    pub type_name: String,
    pub storey: String,
    pub placement: Vec<f64>,
}

/// What `readPackage` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub link: String,
    pub sent_at: String,
    pub rev: f64,
    pub source: PackageSource,
    pub mesh: Mesh,
    pub hash: String,
    pub volume: f64,
    pub closed: bool,
    pub box_: Vec<f64>,
    pub context: Vec<ContextMesh>,
    pub omitted: f64,
    pub prism: Option<Prism>,
}

fn parse_raw(raw: &Value) -> R<Value> {
    if let Value::String(s) = raw {
        let n = s.chars().map(char::len_utf16).sum::<usize>();
        if n > BYTES {
            return fail_vars("partlink.err.toobig", json!({ "n": n, "max": BYTES }));
        }
        return serde_json::from_str(s).or_else(|_| fail("partlink.err.format"));
    }
    Ok(raw.clone())
}

fn check_version(j: &Value) -> R<()> {
    match int_of(j.get("version")) {
        Some(v) if (1.0..=VERSION).contains(&v) => Ok(()),
        _ => fail_vars("partlink.err.version", json!({ "v": j.get("version").cloned().unwrap_or(Value::Null) })),
    }
}

fn link_of(j: &Value) -> R<String> {
    match j.get("link").and_then(Value::as_str) {
        Some(l) if is_link_id(l) => Ok(l.to_string()),
        _ => fail("partlink.err.link"),
    }
}

/// `readPackage(raw)`: a package from the store or a file (untrusted).
pub fn read_package(raw: &Value) -> R<Package> {
    let j = parse_raw(raw)?;
    if j.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return fail("partlink.err.format");
    }
    check_version(&j)?;
    let link = link_of(&j)?;
    let s = j.get("source").filter(|s| s.is_object());
    let (Some(s), true) = (s, !text(j.get("source").and_then(|s| s.get("globalId")), TEXT).is_empty()) else {
        return fail("partlink.err.source");
    };
    let Some(placement) = is_m_value(s.get("placement")) else {
        return fail("partlink.err.source");
    };
    let geo = j.get("geometry");
    let mesh = decode_mesh(geo.and_then(|g| g.get("mesh")), TRIANGLES)?;
    if mesh.indices.is_empty() {
        return fail("partlink.err.empty");
    }
    let ctx: Vec<Value> = match j.get("context").and_then(|c| c.get("meshes")) {
        Some(Value::Array(a)) => a.iter().take(CONTEXT_MESHES).cloned().collect(),
        _ => Vec::new(),
    };
    let mut spent = 0.0;
    let mut context = Vec::new();
    for c in &ctx {
        let m = decode_mesh(c.get("mesh"), CONTEXT_TRIANGLES)?;
        spent += (m.indices.len() as f64) / 3.0;
        if spent > CONTEXT_TRIANGLES {
            break;
        }
        context.push(ContextMesh { id: text(c.get("id"), 64), name: text(c.get("name"), TEXT), cls: text(c.get("cls"), 64), mesh: m });
    }
    let g = geo.cloned().unwrap_or(Value::Null);
    Ok(Package {
        link,
        sent_at: text(j.get("sentAt"), 40),
        rev: int_of(j.get("rev")).filter(|r| *r > 0.0).unwrap_or(0.0),
        source: PackageSource {
            app: text(s.get("app"), 40),
            file: text(s.get("file"), TEXT),
            global_id: text(s.get("globalId"), 64),
            ifc_class: text(s.get("ifcClass"), 64),
            name: text(s.get("name"), TEXT),
            type_name: text(s.get("typeName"), TEXT),
            storey: text(s.get("storey"), TEXT),
            placement,
        },
        hash: text(g.get("hash"), 32),
        volume: js::or(to_number(g.get("volume")), 0.0),
        closed: g.get("closed") == Some(&Value::Bool(true)),
        box_: number_list(g.get("box")).unwrap_or_else(|| mesh_stats(&mesh).box_.to_vec()),
        context,
        omitted: count_of(j.get("context").and_then(|c| c.get("omitted"))),
        prism: g.get("prism").and_then(clean_prism),
        mesh,
    })
}

// ---------------------------------------------------------------- the update PartCraft sends back
/// The arguments of `makeUpdate`.
pub struct UpdateArgs<'a> {
    pub link: &'a str,
    pub rev: f64,
    pub mesh: &'a Mesh,
    /// `{ app, part, file }` (an object; `app` defaults to PartCraft).
    pub from: &'a Value,
    pub base_hash: &'a str,
    pub note: &'a str,
    pub solid: Option<&'a Value>,
    pub now: &'a str,
}

/// `makeUpdate(...)`.
pub fn make_update(a: &UpdateArgs) -> R<Value> {
    if !is_link_id(a.link) {
        return fail("partlink.err.link");
    }
    if !(a.rev.fract() == 0.0 && a.rev >= 1.0) {
        return fail("partlink.err.rev");
    }
    let s = mesh_stats(a.mesh);
    if s.triangles == 0 {
        return fail("partlink.err.empty");
    }
    let app = if truthy(a.from.get("app")) { text(a.from.get("app"), 40) } else { "PartCraft".to_string() };
    let mut out = json!({
        "format": UPDATE_FORMAT, "version": VERSION, "link": a.link, "rev": a.rev, "savedAt": a.now,
        "baseHash": text(Some(&json!(a.base_hash)), 32), "note": text(Some(&json!(a.note)), 400),
        "from": { "app": app, "part": text(a.from.get("part"), TEXT), "file": text(a.from.get("file"), TEXT) },
        "geometry": { "mesh": encode_mesh(a.mesh, false), "hash": mesh_hash(a.mesh, 0.01), "volume": s.volume, "closed": s.closed, "box": s.box_ } });
    if let Some(sol) = a.solid.and_then(clean_solid) {
        out["solid"] = sol.to_json();
    }
    Ok(out)
}

/// The `from` of an update.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateFrom {
    pub app: String,
    pub part: String,
    pub file: String,
}

/// What `readUpdate` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub link: String,
    pub rev: f64,
    pub saved_at: String,
    pub base_hash: String,
    pub note: String,
    pub from: UpdateFrom,
    pub mesh: Mesh,
    pub hash: String,
    pub volume: f64,
    pub closed: bool,
    pub box_: Vec<f64>,
    pub solid: Option<Solid>,
}

/// `readUpdate(raw)`.
pub fn read_update(raw: &Value) -> R<Update> {
    let j = parse_raw(raw)?;
    if j.get("format").and_then(Value::as_str) != Some(UPDATE_FORMAT) {
        return fail("partlink.err.format");
    }
    check_version(&j)?;
    let link = link_of(&j)?;
    let rev = match int_of(j.get("rev")) {
        Some(r) if r >= 1.0 => r,
        _ => return fail("partlink.err.rev"),
    };
    let geo = j.get("geometry");
    let mesh = decode_mesh(geo.and_then(|g| g.get("mesh")), TRIANGLES)?;
    if mesh.indices.is_empty() {
        return fail("partlink.err.empty");
    }
    let g = geo.cloned().unwrap_or(Value::Null);
    let from = j.get("from");
    Ok(Update {
        link,
        rev,
        saved_at: text(j.get("savedAt"), 40),
        base_hash: text(j.get("baseHash"), 32),
        note: text(j.get("note"), 400),
        from: UpdateFrom {
            app: text(from.and_then(|f| f.get("app")), 40),
            part: text(from.and_then(|f| f.get("part")), TEXT),
            file: text(from.and_then(|f| f.get("file")), TEXT),
        },
        hash: text(g.get("hash"), 32),
        volume: js::or(to_number(g.get("volume")), 0.0),
        closed: g.get("closed") == Some(&Value::Bool(true)),
        box_: number_list(g.get("box")).unwrap_or_else(|| mesh_stats(&mesh).box_.to_vec()),
        solid: j.get("solid").and_then(clean_solid),
        mesh,
    })
}

// ---------------------------------------------------------------- what a part file keeps of its link
/// The `bimLink` a part file carries.
#[derive(Clone, Debug, PartialEq)]
pub struct PartRef {
    pub link: String,
    pub global_id: String,
    pub name: String,
    pub ifc_class: String,
    pub file: String,
    pub hash: String,
    pub rev: f64,
    pub prism: Option<Prism>,
}

/// `readRef(raw)`: the `bimLink` a part file carries (untrusted), or `None`.
pub fn read_ref(raw: &Value) -> Option<PartRef> {
    let o = raw.as_object()?;
    let link = o.get("link").and_then(Value::as_str).filter(|l| is_link_id(l))?;
    if text(o.get("globalId"), 64).is_empty() {
        return None;
    }
    Some(PartRef {
        link: link.to_string(),
        global_id: text(o.get("globalId"), 64),
        name: text(o.get("name"), TEXT),
        ifc_class: text(o.get("ifcClass"), 64),
        file: text(o.get("file"), TEXT),
        hash: text(o.get("hash"), 32),
        rev: int_of(o.get("rev")).filter(|r| *r >= 0.0).unwrap_or(0.0),
        prism: o.get("prism").and_then(clean_prism),
    })
}

/// `refFromPackage(pkg)`: the ref for a package just opened as a part.
pub fn ref_from_package(p: &Package) -> PartRef {
    PartRef {
        link: p.link.clone(),
        global_id: p.source.global_id.clone(),
        name: p.source.name.clone(),
        ifc_class: p.source.ifc_class.clone(),
        file: p.source.file.clone(),
        hash: p.hash.clone(),
        rev: js::or(p.rev, 0.0),
        prism: p.prism.clone(),
    }
}

/// Z up (the element's frame) to Y up (PartCraft's): (x, y, z) → (x, z, −y), a flat array.
pub fn z_up_to_y_up(p: &[f64]) -> Vec<f64> {
    let mut o = vec![0.0; p.len()];
    let mut i = 0;
    while i + 2 < p.len() {
        o[i] = at(p, i);
        o[i + 1] = at(p, i + 2);
        o[i + 2] = -at(p, i + 1);
        i += 3;
    }
    o
}

/// Y up to Z up: (x, y, z) → (x, −z, y).
pub fn y_up_to_z_up(p: &[f64]) -> Vec<f64> {
    let mut o = vec![0.0; p.len()];
    let mut i = 0;
    while i + 2 < p.len() {
        o[i] = at(p, i);
        o[i + 1] = -at(p, i + 2);
        o[i + 2] = at(p, i + 1);
        i += 3;
    }
    o
}

// ---------------------------------------------------------------- the state of each link (BimCraft's side)
/// The pending update of a link.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub rev: f64,
    pub hash: String,
    pub volume: f64,
    pub saved_at: String,
    pub note: String,
    pub from: UpdateFrom,
}

/// One link's record.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkRec {
    pub link: String,
    pub global_id: String,
    pub name: String,
    pub ifc_class: String,
    pub model: String,
    pub state: String,
    pub hash: String,
    pub rev: f64,
    pub sent_at: String,
    pub updated_at: String,
    pub pending: Option<Pending>,
    pub stale: bool,
    pub from: String,
}

impl LinkRec {
    /// The JSON row (as `JSON.stringify` writes the JavaScript's record).
    pub fn to_json(&self) -> Value {
        let pending = self.pending.as_ref().map_or(Value::Null, |p| {
            json!({ "rev": p.rev, "hash": p.hash, "volume": p.volume, "savedAt": p.saved_at, "note": p.note,
                    "from": { "app": p.from.app, "part": p.from.part, "file": p.from.file } })
        });
        json!({ "link": self.link, "globalId": self.global_id, "name": self.name, "ifcClass": self.ifc_class, "model": self.model,
                "state": self.state, "hash": self.hash, "rev": self.rev, "sentAt": self.sent_at, "updatedAt": self.updated_at,
                "pending": pending, "stale": self.stale, "from": self.from })
    }
}

/// The arguments of `LinkBook.sent`.
pub struct SentArgs<'a> {
    pub link: &'a str,
    pub global_id: &'a str,
    pub name: &'a str,
    pub ifc_class: &'a str,
    pub model: &'a str,
    pub hash: &'a str,
    pub rev: f64,
    pub now: &'a str,
}

/// The state of each link: sent → changed → accepted | rejected.
#[derive(Clone, Debug, Default)]
pub struct LinkBook {
    rows: Vec<LinkRec>,
}

impl LinkBook {
    pub fn new(rows: Vec<LinkRec>) -> LinkBook {
        let mut b = LinkBook::default();
        for r in rows {
            b.set(r);
        }
        b
    }
    fn set(&mut self, rec: LinkRec) {
        match self.rows.iter().position(|r| r.link == rec.link) {
            Some(i) => {
                if let Some(slot) = self.rows.get_mut(i) {
                    *slot = rec;
                }
            }
            None => self.rows.push(rec),
        }
    }
    pub fn get(&self, link: &str) -> Option<&LinkRec> {
        self.rows.iter().find(|r| r.link == link)
    }
    fn get_mut(&mut self, link: &str) -> Option<&mut LinkRec> {
        self.rows.iter_mut().find(|r| r.link == link)
    }
    /// The records, the most recently updated first.
    pub fn list(&self) -> Vec<&LinkRec> {
        let mut v: Vec<&LinkRec> = self.rows.iter().collect();
        v.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        v
    }
    pub fn by_element(&self, global_id: &str) -> Vec<&LinkRec> {
        self.list().into_iter().filter(|r| r.global_id == global_id).collect()
    }
    pub fn changed(&self) -> Vec<&LinkRec> {
        self.list().into_iter().filter(|r| r.state == "changed").collect()
    }
    /// An element went out. A second send of the same element reuses its link (one link per element).
    pub fn sent(&mut self, a: &SentArgs) -> LinkRec {
        let had = self.by_element(a.global_id).first().map(|r| (r.link.clone(), r.rev));
        let rec = LinkRec {
            link: had.as_ref().map_or_else(|| a.link.to_string(), |h| h.0.clone()),
            global_id: a.global_id.to_string(),
            name: text(Some(&json!(a.name)), TEXT),
            ifc_class: text(Some(&json!(a.ifc_class)), 64),
            model: text(Some(&json!(a.model)), TEXT),
            state: "sent".into(),
            hash: a.hash.to_string(),
            rev: had.as_ref().map_or(a.rev, |h| h.1),
            sent_at: a.now.to_string(),
            updated_at: a.now.to_string(),
            pending: None,
            stale: false,
            from: String::new(),
        };
        self.set(rec.clone());
        rec
    }
    /// An update arrived: the record, or `None` for an unknown link, an older revision or a copy already taken.
    pub fn receive(&mut self, update: &Update, current_hash: Option<&str>, now: &str) -> Option<LinkRec> {
        let r = self.get_mut(&update.link)?;
        if update.rev <= js::or(r.rev, 0.0) {
            return None;
        }
        if r.pending.as_ref().is_some_and(|p| update.rev <= p.rev) {
            return None;
        }
        r.pending = Some(Pending {
            rev: update.rev,
            hash: update.hash.clone(),
            volume: update.volume,
            saved_at: update.saved_at.clone(),
            note: update.note.clone(),
            from: update.from.clone(),
        });
        r.state = "changed".into();
        r.updated_at = now.to_string();
        r.stale = current_hash.is_some_and(|c| !update.base_hash.is_empty() && update.base_hash != c);
        Some(r.clone())
    }
    /// The person took the update.
    pub fn accept(&mut self, link: &str, hash: Option<&str>, now: &str) -> Option<LinkRec> {
        let r = self.get_mut(link)?;
        if r.state != "changed" {
            return None;
        }
        let p = r.pending.take()?;
        r.rev = p.rev;
        r.hash = match hash {
            Some(h) if !h.is_empty() => h.to_string(),
            _ => p.hash,
        };
        r.from = p.from.app;
        r.state = "accepted".into();
        r.stale = false;
        r.updated_at = now.to_string();
        Some(r.clone())
    }
    /// The person kept the element as it was.
    pub fn reject(&mut self, link: &str, now: &str) -> Option<LinkRec> {
        let r = self.get_mut(link)?;
        if r.state != "changed" {
            return None;
        }
        let p = r.pending.take()?;
        r.rev = p.rev;
        r.state = "rejected".into();
        r.stale = false;
        r.updated_at = now.to_string();
        Some(r.clone())
    }
    pub fn to_json(&self) -> Value {
        Value::Array(self.list().iter().map(|r| r.to_json()).collect())
    }
}

/// `psetRows(rec)`: the rows of the element's CadCraft_PartLink property set.
pub fn pset_rows(rec: &LinkRec) -> Vec<(&'static str, Value)> {
    vec![
        ("LinkId", json!(rec.link)),
        ("Status", json!(rec.state)),
        ("Revision", json!(js::or(rec.rev, 0.0))),
        ("Source", json!(if rec.from.is_empty() { "BimCraft" } else { rec.from.as_str() })),
        ("Hash", json!(rec.hash)),
    ]
}

// ---------------------------------------------------------------- where it waits between the two pages
/// The store kinds: `package`, `update`, `pending`, `book`.
pub trait Store {
    fn put(&mut self, kind: &str, key: &str, value: &Value);
    fn get(&self, kind: &str, key: &str) -> Option<Value>;
    fn delete(&mut self, kind: &str, key: &str);
    fn keys(&self, kind: &str) -> Vec<String>;
}

/// `memoryStore()`: the store in memory (keys keep insertion order).
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    kinds: HashMap<String, Vec<(String, Value)>>,
}

impl Store for MemoryStore {
    fn put(&mut self, kind: &str, key: &str, value: &Value) {
        let m = self.kinds.entry(kind.to_string()).or_default();
        match m.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value.clone(),
            None => m.push((key.to_string(), value.clone())),
        }
    }
    fn get(&self, kind: &str, key: &str) -> Option<Value> {
        self.kinds.get(kind)?.iter().find(|(k, _)| k == key).map(|e| e.1.clone())
    }
    fn delete(&mut self, kind: &str, key: &str) {
        if let Some(m) = self.kinds.get_mut(kind) {
            m.retain(|(k, _)| k != key);
        }
    }
    fn keys(&self, kind: &str) -> Vec<String> {
        self.kinds.get(kind).map(|m| m.iter().map(|e| e.0.clone()).collect()).unwrap_or_default()
    }
}

/// `takeUpdates(store, book, { currentHash })`: every update waiting for a link the book knows.
pub fn take_updates(
    store: &mut dyn Store,
    book: &mut LinkBook,
    current_hash: &dyn Fn(&LinkRec) -> Option<String>,
    now: &str,
) -> Vec<LinkRec> {
    let mut out = Vec::new();
    for link in store.keys("update") {
        if book.get(&link).is_none() {
            continue;
        }
        let raw = store.get("update", &link).unwrap_or(Value::Null);
        let Ok(up) = read_update(&raw) else {
            store.delete("update", &link);
            continue;
        };
        let ch = book.get(&link).and_then(current_hash);
        if let Some(r) = book.receive(&up, ch.as_deref(), now) {
            out.push(r);
            store.put("pending", &link, &raw);
        }
        store.delete("update", &link);
    }
    out
}
