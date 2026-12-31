//! landscape/glb.js — a plant record's own 3D model from a binary glTF 2.0 file (.glb), geometry only (0.8 LA.7). Written from the Khronos
//! glTF 2.0 specification (GLB container § 4.4, accessors § 3.6, nodes and transforms § 3.5).
//!
//! The file is untrusted. Nothing is fetched: a buffer or image that names a URI is never loaded (a .glb carries its own data; a model that
//! needs another file is refused). Nothing is evaluated: the JSON chunk goes through the JSON parser only. Every index, offset, stride and
//! count is checked against what it points at. Caps ([`GlbLimits`]): file size, JSON size, triangles and vertices (after instancing), nodes
//! visited, node depth, images (count, bytes, and each PNG/JPEG's width and height read from its header — textures are never decoded or
//! kept). Compressed or quantized geometry (Draco, meshopt, KHR_mesh_quantization) and sparse accessors are refused.
//!
//! glTF is Y up; the result is Z up: (x, y, z) → (x, −z, y). The error is the JavaScript's code: 'too-big' | 'bad-glb' | 'unsupported' |
//! 'external' | 'empty'.

#![allow(
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::js;
use crate::js::JsHypot;
use serde_json::Value;

/// `GLB_LIMITS`.
#[derive(Clone, Copy, Debug)]
pub struct GlbLimits {
    pub bytes: f64,
    pub json: f64,
    pub tris: f64,
    pub nodes: f64,
    pub depth: f64,
    pub images: f64,
    pub image_bytes: f64,
    pub texture_side: f64,
}
impl Default for GlbLimits {
    fn default() -> Self {
        GlbLimits {
            bytes: 32.0 * 1024.0 * 1024.0,
            json: 4.0 * 1024.0 * 1024.0,
            tris: 50000.0,
            nodes: 10000.0,
            depth: 32.0,
            images: 64.0,
            image_bytes: 16.0 * 1024.0 * 1024.0,
            texture_side: 4096.0,
        }
    }
}

/// What `readGlbModel` makes.
#[derive(Clone, Debug)]
pub struct GlbModel {
    /// x, y, z with z up
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    /// 'lines' | 'external-image' | 'image-unread'
    pub notes: Vec<&'static str>,
}

type R<T> = Result<T, &'static str>;
const MAGIC: u32 = 0x4654_6c67;
const JSON_CHUNK: u32 = 0x4e4f_534a;
const BIN_CHUNK: u32 = 0x004e_4942;

/// `Number.isInteger(v)`.
fn int(v: Option<&Value>) -> Option<i64> {
    let x = v?.as_f64()?;
    (x.is_finite() && x.fract() == 0.0 && x.abs() <= 9_007_199_254_740_991.0).then_some(x as i64)
}
fn is_obj(v: Option<&Value>) -> bool {
    v.is_some_and(Value::is_object)
}
/// `isIdx(v, arr)`.
fn idx_of(v: Option<&Value>, arr: Option<&Value>) -> Option<usize> {
    let n = int(v)?;
    let a = arr?.as_array()?;
    (n >= 0 && (n as usize) < a.len()).then_some(n as usize)
}
fn fin(v: &Value) -> bool {
    v.as_f64().is_some_and(f64::is_finite)
}

/// `imageSize(bytes)`: width and height from a PNG or JPEG header.
pub fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 12 {
        return None;
    }
    if b.len() >= 24 && b[0] == 0x89 && b[1] == 0x50 && b[2] == 0x4e && b[3] == 0x47 {
        let be = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        return Some((be(16), be(20)));
    }
    if b[0] == 0xff && b[1] == 0xd8 {
        let mut i = 2usize;
        let mut n = 0;
        while n < 10000 && i + 9 < b.len() {
            if b[i] != 0xff {
                return None;
            }
            let m = b[i + 1];
            if m == 0xff {
                i += 1;
                n += 1;
                continue;
            }
            if (0xc0..=0xcf).contains(&m) && m != 0xc4 && m != 0xc8 && m != 0xcc {
                return Some(((u32::from(b[i + 7]) << 8) | u32::from(b[i + 8]), (u32::from(b[i + 5]) << 8) | u32::from(b[i + 6])));
            }
            if m == 0xd8 || (0xd0..=0xd7).contains(&m) {
                i += 2;
                n += 1;
                continue;
            }
            i += 2 + ((usize::from(b[i + 2]) << 8) | usize::from(b[i + 3]));
            n += 1;
        }
    }
    None
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// The GLB container → (json, bin range).
fn container(u8s: &[u8], l: &GlbLimits) -> R<(Value, Option<(usize, usize)>)> {
    if u8s.len() as f64 > l.bytes {
        return Err("too-big");
    }
    if u8s.len() < 20 {
        return Err("bad-glb");
    }
    if le32(u8s, 0) != MAGIC {
        return Err("bad-glb");
    }
    if le32(u8s, 4) != 2 {
        return Err("unsupported");
    }
    let total = le32(u8s, 8) as usize;
    if total > u8s.len() || total < 20 {
        return Err("bad-glb");
    }
    let (mut off, mut json, mut bin) = (12usize, None, None);
    let mut n = 0;
    while off + 8 <= total && n < 64 {
        let len = le32(u8s, off) as usize;
        let ty = le32(u8s, off + 4);
        let start = off + 8;
        if len > total - start {
            return Err("bad-glb");
        }
        if n == 0 {
            if ty != JSON_CHUNK {
                return Err("bad-glb");
            }
            if len as f64 > l.json {
                return Err("too-big");
            }
            let chunk = &u8s[start..start + len];
            let chunk = chunk.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(chunk); // TextDecoder drops a byte order mark
            let text = std::str::from_utf8(chunk).map_err(|_| "bad-glb")?;
            json = Some(serde_json::from_str::<Value>(text).map_err(|_| "bad-glb")?);
        } else if ty == BIN_CHUNK && bin.is_none() {
            bin = Some((start, start + len));
        }
        off = start + len + ((4 - (len % 4)) % 4);
        n += 1;
    }
    let json = json.unwrap_or(Value::Null);
    let ok = is_obj(Some(&json)) && is_obj(json.get("asset")) && {
        let v = json["asset"].get("version");
        let s = match v {
            None | Some(Value::Null) => String::new(),
            Some(x) => js::to_js_string(x),
        };
        s.starts_with("2.") && s.len() >= 2 && s.as_bytes().get(1) == Some(&b'.')
    };
    if !ok {
        return Err("bad-glb");
    }
    Ok((json, bin))
}

/// The bytes a buffer view stands for (only the GLB's own buffer; a URI is never followed): (start, end, stride).
fn view_bytes<'a>(json: &'a Value, bin: Option<(usize, usize)>, vi: Option<&Value>) -> R<(usize, usize, Option<&'a Value>)> {
    let i = idx_of(vi, json.get("bufferViews")).ok_or("bad-glb")?;
    let bv = &json["bufferViews"][i];
    if !bv.is_object() {
        return Err("bad-glb");
    }
    let bi = idx_of(bv.get("buffer"), json.get("buffers")).ok_or("bad-glb")?;
    let buf = &json["buffers"][bi];
    if !buf.is_object() {
        return Err("bad-glb");
    }
    if buf.get("uri").is_some() {
        return Err("external");
    }
    let (bs, be) = bin.ok_or("bad-glb")?;
    let o = match bv.get("byteOffset") {
        None | Some(Value::Null) => Some(0),
        v => int(v),
    };
    let n = int(bv.get("byteLength"));
    let (Some(o), Some(n)) = (o, n) else { return Err("bad-glb") };
    let blen = (be - bs) as i64;
    if o < 0 || n < 0 || o + n > blen || int(buf.get("byteLength")).is_some_and(|bl| o + n > bl) {
        return Err("bad-glb");
    }
    Ok((bs + o as usize, bs + (o + n) as usize, bv.get("byteStride")))
}

enum Want {
    Pos,
    Idx,
}
enum Acc {
    Pos(Vec<f32>),
    Idx(Vec<u32>),
}

/// One accessor's numbers, checked: positions (VEC3 float) or indices (SCALAR unsigned).
fn read_accessor(json: &Value, data: &[u8], bin: Option<(usize, usize)>, ai: Option<&Value>, want: &Want) -> R<Acc> {
    let i = idx_of(ai, json.get("accessors")).ok_or("bad-glb")?;
    let a = &json["accessors"][i];
    if !a.is_object() {
        return Err("bad-glb");
    }
    if a.get("sparse").is_some() {
        return Err("unsupported");
    }
    let nc = match a.get("type").and_then(Value::as_str) {
        Some("SCALAR") => 1usize,
        Some("VEC3") => 3,
        _ => 0,
    };
    let ct = a.get("componentType").and_then(Value::as_f64);
    let cs = match ct {
        Some(5121.0) => 1usize,
        Some(5123.0) => 2,
        Some(c) if c == 5125.0 || c == 5126.0 => 4,
        _ => 0,
    };
    let count = match int(a.get("count")) {
        Some(c) if c >= 0 => c as usize,
        _ => return Err("bad-glb"),
    };
    let truthy = js::truthy(a.get("normalized"));
    let ty = a.get("type").and_then(Value::as_str);
    if matches!(want, Want::Pos) && (ty != Some("VEC3") || ct != Some(5126.0) || truthy) {
        return Err("unsupported");
    }
    if matches!(want, Want::Idx) && (ty != Some("SCALAR") || ![5121.0, 5123.0, 5125.0].iter().any(|c| Some(*c) == ct)) {
        return Err("bad-glb");
    }
    if nc == 0 || cs == 0 {
        return Err("bad-glb");
    }
    if count == 0 {
        return Ok(match want {
            Want::Pos => Acc::Pos(Vec::new()),
            Want::Idx => Acc::Idx(Vec::new()),
        });
    }
    if a.get("bufferView").is_none() {
        return Err("bad-glb");
    }
    let (s, e, st) = view_bytes(json, bin, a.get("bufferView"))?;
    let bytes = &data[s..e];
    let elem = (nc * cs) as i64;
    let stride = match st {
        None => Some(elem),
        v => int(v),
    };
    let off = match a.get("byteOffset") {
        None | Some(Value::Null) => Some(0),
        v => int(v),
    };
    let Some(stride) = stride else { return Err("bad-glb") };
    if stride < elem || stride > 252 || stride % cs as i64 != 0 {
        return Err("bad-glb");
    }
    let Some(off) = off else { return Err("bad-glb") };
    if off < 0 || off % cs as i64 != 0 || off + stride * (count as i64 - 1) + elem > bytes.len() as i64 {
        return Err("bad-glb");
    }
    let (off, stride) = (off as usize, stride as usize);
    match want {
        Want::Pos => {
            let mut out = Vec::with_capacity(count * 3);
            for i in 0..count {
                for k in 0..3 {
                    let p = off + i * stride + k * 4;
                    let v = f32::from_le_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]]);
                    if !v.is_finite() {
                        return Err("bad-glb");
                    }
                    out.push(v);
                }
            }
            Ok(Acc::Pos(out))
        }
        Want::Idx => {
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let p = off + i * stride;
                out.push(match cs {
                    1 => u32::from(bytes[p]),
                    2 => u32::from(u16::from_le_bytes([bytes[p], bytes[p + 1]])),
                    _ => u32::from_le_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]]),
                });
            }
            Ok(Acc::Idx(out))
        }
    }
}

type M = [f64; 16];
const IDENT: M = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// Column-major 4×4 product a·b.
fn mul(a: &M, b: &M) -> M {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + r] * b[c * 4 + k];
            }
            o[c * 4 + r] = s;
        }
    }
    o
}
/// `Math.hypot2(a, b, c, d)` (V8's).
fn hypot4(v: [f64; 4]) -> f64 {
    cc_m3d::js::hypot(&v)
}
fn nums(v: &Value, n: usize) -> Option<Vec<f64>> {
    let a = v.as_array()?;
    if a.len() != n || !a.iter().all(fin) {
        return None;
    }
    a.iter().map(Value::as_f64).collect()
}
fn node_matrix(n: &Value) -> R<M> {
    if let Some(m) = n.get("matrix") {
        let v = nums(m, 16).ok_or("bad-glb")?;
        let mut o = [0.0; 16];
        o.copy_from_slice(&v);
        return Ok(o);
    }
    let get = |k: &str, d: &[f64], len: usize| -> R<Vec<f64>> {
        match n.get(k) {
            None => Ok(d.to_vec()),
            Some(v) => nums(v, len).ok_or("bad-glb"),
        }
    };
    let t = get("translation", &[0.0, 0.0, 0.0], 3)?;
    let r = get("rotation", &[0.0, 0.0, 0.0, 1.0], 4)?;
    let s = get("scale", &[1.0, 1.0, 1.0], 3)?;
    let (x, y, z, w) = (r[0], r[1], r[2], r[3]);
    let h = hypot4([x, y, z, w]);
    let l = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    let (qx, qy, qz, qw) = (x / l, y / l, z / l, w / l);
    let mut m: M = [
        1.0 - 2.0 * (qy * qy + qz * qz),
        2.0 * (qx * qy + qz * qw),
        2.0 * (qx * qz - qy * qw),
        0.0,
        2.0 * (qx * qy - qz * qw),
        1.0 - 2.0 * (qx * qx + qz * qz),
        2.0 * (qy * qz + qx * qw),
        0.0,
        2.0 * (qx * qz + qy * qw),
        2.0 * (qy * qz - qx * qw),
        1.0 - 2.0 * (qx * qx + qy * qy),
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ];
    for c in 0..3 {
        for k in 0..3 {
            m[c * 4 + k] *= s[c];
        }
    }
    m[12] = t[0];
    m[13] = t[1];
    m[14] = t[2];
    Ok(m)
}

/// A primitive's triangles as index triples into its own vertices (strips and fans turned into lists).
fn triangles(mode: i64, idx: Option<&[u32]>, nv: usize) -> Vec<u32> {
    let n = idx.map_or(nv, <[u32]>::len);
    let at = |i: usize| -> u32 { idx.map_or(i as u32, |a| a[i]) };
    let mut out = Vec::new();
    match mode {
        4 => {
            let mut i = 0;
            while i + 2 < n {
                out.extend([at(i), at(i + 1), at(i + 2)]);
                i += 3;
            }
        }
        5 => {
            let mut i = 0;
            while i + 2 < n {
                if i % 2 == 1 {
                    out.extend([at(i + 1), at(i), at(i + 2)]);
                } else {
                    out.extend([at(i), at(i + 1), at(i + 2)]);
                }
                i += 1;
            }
        }
        6 => {
            let mut i = 1;
            while i + 1 < n {
                out.extend([at(0), at(i), at(i + 1)]);
                i += 1;
            }
        }
        _ => {}
    }
    out
}
fn tri_count(mode: i64, n: i64) -> i64 {
    match mode {
        4 => n.div_euclid(3),
        5 | 6 => (n - 2).max(0),
        _ => 0,
    }
}

struct Draw<'a> {
    pr: &'a Value,
    m: M,
    mode: i64,
}
struct Walk<'a> {
    json: &'a Value,
    nodes: &'a [Value],
    meshes: &'a [Value],
    l: GlbLimits,
    draws: Vec<Draw<'a>>,
    notes: Vec<&'static str>,
    tris: f64,
    verts: f64,
    visits: f64,
}
impl<'a> Walk<'a> {
    fn walk(&mut self, ni: Option<&'a Value>, parent: &M, depth: f64, path: &mut Vec<usize>) -> R<()> {
        let i = int(ni).filter(|n| *n >= 0 && (*n as usize) < self.nodes.len()).map(|n| n as usize).ok_or("bad-glb")?;
        let n = &self.nodes[i];
        if !n.is_object() {
            return Err("bad-glb");
        }
        if depth > self.l.depth || path.contains(&i) {
            return Err("bad-glb");
        }
        self.visits += 1.0;
        if self.visits > self.l.nodes {
            return Err("too-big");
        }
        let m = mul(parent, &node_matrix(n)?);
        if n.get("extensions").is_some_and(|e| js::truthy(Some(e)))
            && is_obj(n.get("extensions"))
            && js::truthy(n["extensions"].get("EXT_mesh_gpu_instancing"))
        {
            return Err("unsupported");
        }
        if let Some(mi) = n.get("mesh") {
            let k = idx_of(Some(mi), Some(&Value::Array(self.meshes.to_vec()))).filter(|k| self.meshes[*k].is_object()).ok_or("bad-glb")?;
            let mesh = &self.meshes[k];
            let prims = mesh.get("primitives").and_then(Value::as_array).ok_or("bad-glb")?;
            for pr in prims {
                if !pr.is_object() || !is_obj(pr.get("attributes")) {
                    return Err("bad-glb");
                }
                if is_obj(pr.get("extensions")) && pr["extensions"].as_object().is_some_and(|o| !o.is_empty()) {
                    return Err("unsupported"); // Draco and the like
                }
                let mode = match pr.get("mode") {
                    None | Some(Value::Null) => 4,
                    Some(v) => match v.as_f64() {
                        Some(x) if (0.0..=6.0).contains(&x) && x.fract() == 0.0 => x as i64,
                        _ => return Err("bad-glb"),
                    },
                };
                if mode < 4 {
                    if !self.notes.contains(&"lines") {
                        self.notes.push("lines");
                    }
                    continue;
                }
                let accs = self.json.get("accessors");
                let pa = idx_of(pr["attributes"].get("POSITION"), accs).map(|k| &self.json["accessors"][k]).ok_or("bad-glb")?;
                let ia = match pr.get("indices") {
                    None => None,
                    Some(v) => Some(idx_of(Some(v), accs).map(|k| &self.json["accessors"][k]).ok_or("bad-glb")?),
                };
                let cnt = match ia {
                    Some(a) => int(a.get("count")),
                    None => int(pa.get("count")),
                };
                let Some(cnt) = cnt.filter(|c| *c >= 0) else { return Err("bad-glb") };
                self.tris += tri_count(mode, cnt) as f64;
                self.verts += int(pa.get("count")).map_or(0.0, |c| c as f64);
                if self.tris > self.l.tris || self.verts > 3.0 * self.l.tris {
                    return Err("too-big"); // vertices too: a few indices into a huge position list is refused
                }
                self.draws.push(Draw { pr, m, mode });
            }
        }
        if let Some(ch) = n.get("children") {
            let Some(ch) = ch.as_array() else { return Err("bad-glb") };
            path.push(i);
            for c in ch {
                self.walk(Some(c), &m, depth + 1.0, path)?;
            }
            path.pop();
        }
        Ok(())
    }
}

/// `readGlbModel(bytes, limits)`.
pub fn read_glb_model(bytes: &[u8], l: &GlbLimits) -> R<GlbModel> {
    let (json, bin) = container(bytes, l)?;
    let mut notes: Vec<&'static str> = Vec::new();
    if let Some(ex) = json.get("extensionsRequired").and_then(Value::as_array) {
        for e in ex {
            let s = js::to_js_string(e);
            let harmless = s.starts_with("KHR_materials_") || s.starts_with("KHR_texture_");
            if !harmless {
                return Err("unsupported");
            }
        }
    }
    // images: never decoded or kept; checked so an oversized texture is refused rather than carried
    let empty: Vec<Value> = Vec::new();
    let images = json.get("images").and_then(Value::as_array).unwrap_or(&empty);
    if images.len() as f64 > l.images {
        return Err("too-big");
    }
    let mut img_bytes = 0.0;
    for im in images {
        if !im.is_object() {
            return Err("bad-glb");
        }
        if im.get("uri").is_some() {
            if !notes.contains(&"external-image") {
                notes.push("external-image");
            }
            continue;
        }
        let Some(bv) = im.get("bufferView") else { continue };
        let (s, e, _) = view_bytes(&json, bin, Some(bv))?;
        img_bytes += (e - s) as f64;
        if img_bytes > l.image_bytes {
            return Err("too-big");
        }
        let Some((w, h)) = image_size(&bytes[s..e]) else {
            if !notes.contains(&"image-unread") {
                notes.push("image-unread");
            }
            continue;
        };
        if f64::from(w) > l.texture_side || f64::from(h) > l.texture_side {
            return Err("too-big");
        }
    }
    let nodes = json.get("nodes").and_then(Value::as_array).unwrap_or(&empty);
    let meshes = json.get("meshes").and_then(Value::as_array).unwrap_or(&empty);
    // the scene's root nodes (else every node that is no other node's child)
    let sc = match json.get("scene") {
        None | Some(Value::Null) => Some(Value::from(0)),
        Some(v) => Some(v.clone()),
    };
    let roots: Vec<Value> = match idx_of(sc.as_ref(), json.get("scenes")) {
        Some(k) if is_obj(json["scenes"].get(k)) => json["scenes"][k].get("nodes").and_then(Value::as_array).cloned().unwrap_or_default(),
        _ => {
            let mut child: Vec<i64> = Vec::new();
            for n in nodes {
                if n.is_object()
                    && let Some(cs) = n.get("children").and_then(Value::as_array)
                {
                    child.extend(cs.iter().filter_map(|c| int(Some(c))));
                }
            }
            (0..nodes.len()).filter(|i| !child.contains(&(*i as i64))).map(Value::from).collect()
        }
    };
    // first pass: what will be drawn (mesh, matrix), with the triangle count checked before any data is read
    let mut w = Walk { json: &json, nodes, meshes, l: *l, draws: Vec::new(), notes, tris: 0.0, verts: 0.0, visits: 0.0 };
    for r in &roots {
        w.walk(Some(r), &IDENT, 0.0, &mut Vec::new())?;
    }
    let (draws, notes) = (std::mem::take(&mut w.draws), w.notes.clone());
    // second pass: read, transform, Y up → Z up
    let mut pos: Vec<f64> = Vec::new();
    let mut ind: Vec<u32> = Vec::new();
    for Draw { pr, m, mode } in &draws {
        let Acc::Pos(p) = read_accessor(&json, bytes, bin, pr["attributes"].get("POSITION"), &Want::Pos)? else { return Err("bad-glb") };
        let nv = p.len() / 3;
        let ix = match pr.get("indices") {
            None => None,
            Some(v) => match read_accessor(&json, bytes, bin, Some(v), &Want::Idx)? {
                Acc::Idx(i) => Some(i),
                Acc::Pos(_) => return Err("bad-glb"),
            },
        };
        if ix.as_ref().is_some_and(|i| i.iter().any(|v| *v as usize >= nv)) {
            return Err("bad-glb");
        }
        let base = (pos.len() / 3) as u32;
        for i in 0..nv {
            let (x, y, z) = (f64::from(p[i * 3]), f64::from(p[i * 3 + 1]), f64::from(p[i * 3 + 2]));
            let xx = m[0] * x + m[4] * y + m[8] * z + m[12];
            let yy = m[1] * x + m[5] * y + m[9] * z + m[13];
            let zz = m[2] * x + m[6] * y + m[10] * z + m[14];
            if !xx.is_finite() || !yy.is_finite() || !zz.is_finite() {
                return Err("bad-glb");
            }
            pos.extend([xx, -zz, yy]);
        }
        let mut tri = triangles(*mode, ix.as_deref(), nv);
        let det = m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2]);
        if det < 0.0 {
            let mut i = 0;
            while i + 2 < tri.len() {
                tri.swap(i + 1, i + 2); // a mirrored node keeps its faces outward
                i += 3;
            }
        }
        ind.extend(tri.iter().map(|v| base + v));
    }
    if ind.len() < 3 {
        return Err("empty");
    }
    Ok(GlbModel { positions: pos.iter().map(|v| *v as f32).collect(), indices: ind, notes })
}
