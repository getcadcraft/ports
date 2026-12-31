//! `io/meshfmt/core.js` (modelcraft 0.17.0): the parts of the mesh / scene readers' shared core that the Blender reader
//! (`read_blend`) and the other readers stand on: the neutral scene, errors, notes, gzip, matrices (row-vector, 4x4 flat,
//! translation in 12..14), `MeshBuilder`, `sane` and `mergeMeshes`. DOM-free; files are untrusted.
//!
//! Not ported here (nothing in this crate reads them yet): the small XML parser, `primitive`, `measure`, `b64`, `nums`, `fan`,
//! `lin` and `asText`. `inflate` is synchronous and handles gzip only (the one kind `readBlend` uses); a gzip stream that
//! the browser's `DecompressionStream` rejects (bad header, bad data, wrong check value or length, truncated, bytes after the
//! end) is a `TypeError` here as there.

use serde_json::Map;

/// `LIMITS`
pub const LIM_VERTICES: f64 = 20_000_000.0;
pub const LIM_FACES: f64 = 20_000_000.0;
pub const LIM_BYTES: usize = 512 * 1_048_576;
pub const LIM_XML_DEPTH: usize = 200;

/// What a reader throws: a `MeshFmtError` (`This X file is damaged: why.`), or the JS runtime's own error by name
/// (`RangeError` for a read outside a DataView, `TypeError` for a missing table, and so on).
#[derive(Clone, Debug, PartialEq)]
pub struct MfError {
    pub kind: &'static str,
    pub message: String,
    /// the JS `e.code` (an fzstd error's number)
    pub code: Option<u8>,
}
impl MfError {
    pub fn new(kind: &'static str, message: impl Into<String>) -> MfError {
        MfError { kind, message: message.into(), code: None }
    }
}
impl std::fmt::Display for MfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}
/// `bad(fmt, why)`
pub fn bad(fmt: &str, why: &str) -> MfError {
    MfError::new("MeshFmtError", format!("This {fmt} file is damaged: {why}."))
}

/// A mesh: `P` x y z per vertex, `counts` corners per face, `idx` vertex per corner, optional colours (r g b a, sRGB 0-1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MfMesh {
    pub name: String,
    pub p: Vec<f64>,
    pub counts: Vec<i32>,
    pub idx: Vec<i32>,
    pub colors: Option<Vec<f32>>,
    pub face_colors: Option<Vec<f32>>,
}
/// A point cloud.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MfPoints {
    pub p: Vec<f32>,
    pub c: Option<Vec<u8>>,
    pub count: f64,
    pub shown: f64,
    pub of: f64,
}
/// The neutral scene every reader returns (`newScene`).
#[derive(Clone, Debug, PartialEq)]
pub struct MfScene {
    pub format: String,
    /// 'y' | 'z'
    pub up: String,
    /// metres per file unit
    pub unit: Option<f64>,
    pub meshes: Vec<MfMesh>,
    pub points: Option<MfPoints>,
    /// text → how many times (in the order first noted)
    pub notes: Vec<(String, f64)>,
    pub info: Map<String, serde_json::Value>,
}
/// `newScene(format, up, unit)`
pub fn new_scene(format: &str, up: &str, unit: Option<f64>) -> MfScene {
    MfScene { format: format.to_string(), up: up.to_string(), unit, meshes: Vec::new(), points: None, notes: Vec::new(), info: Map::new() }
}
/// `note(scene, text, n)`
pub fn note(scene: &mut MfScene, text: &str, n: f64) {
    match scene.notes.iter_mut().find(|e| e.0 == text) {
        Some(e) => e.1 += n,
        None => scene.notes.push((text.to_string(), n)),
    }
}

/// `startsWith(b, s, at)`
pub fn starts_with(b: &[u8], s: &str, at: usize) -> bool {
    s.bytes().enumerate().all(|(i, c)| b.get(at + i) == Some(&c))
}
/// `isGzip(b)`
pub fn is_gzip(b: &[u8]) -> bool {
    b.first() == Some(&0x1f) && b.get(1) == Some(&0x8b)
}

/// A DataView over bytes: reads outside it are a `RangeError`; an offset that is NaN reads at 0 (`ToIndex`).
pub struct Dv<'a> {
    pub b: &'a [u8],
}
/// `dvOf(b)`
pub fn dv_of(b: &[u8]) -> Dv<'_> {
    Dv { b }
}
impl<'a> Dv<'a> {
    fn at(&self, o: f64, n: usize) -> Result<&'a [u8], MfError> {
        let o = if o.is_nan() { 0.0 } else { o.trunc() };
        if o < 0.0 || o + n as f64 > self.b.len() as f64 {
            return Err(MfError::new("RangeError", "Offset is outside the bounds of the DataView"));
        }
        let s = o as usize;
        self.b.get(s..s + n).ok_or_else(|| MfError::new("RangeError", "Offset is outside the bounds of the DataView"))
    }
    fn arr<const N: usize>(&self, o: f64, le: bool) -> Result<[u8; N], MfError> {
        let s = self.at(o, N)?;
        let mut a = [0u8; N];
        a.copy_from_slice(s);
        if !le {
            a.reverse();
        }
        Ok(a)
    }
    pub fn get_u8(&self, o: f64) -> Result<u8, MfError> {
        Ok(self.at(o, 1)?[0])
    }
    pub fn get_i8(&self, o: f64) -> Result<i8, MfError> {
        Ok(self.at(o, 1)?[0] as i8)
    }
    pub fn get_u16(&self, o: f64, le: bool) -> Result<u16, MfError> {
        Ok(u16::from_le_bytes(self.arr::<2>(o, le)?))
    }
    pub fn get_i16(&self, o: f64, le: bool) -> Result<i16, MfError> {
        Ok(i16::from_le_bytes(self.arr::<2>(o, le)?))
    }
    pub fn get_u32(&self, o: f64, le: bool) -> Result<u32, MfError> {
        Ok(u32::from_le_bytes(self.arr::<4>(o, le)?))
    }
    pub fn get_i32(&self, o: f64, le: bool) -> Result<i32, MfError> {
        Ok(i32::from_le_bytes(self.arr::<4>(o, le)?))
    }
    pub fn get_f32(&self, o: f64, le: bool) -> Result<f32, MfError> {
        Ok(f32::from_le_bytes(self.arr::<4>(o, le)?))
    }
    pub fn get_u64(&self, o: f64, le: bool) -> Result<u64, MfError> {
        Ok(u64::from_le_bytes(self.arr::<8>(o, le)?))
    }
    pub fn get_i64(&self, o: f64, le: bool) -> Result<i64, MfError> {
        Ok(i64::from_le_bytes(self.arr::<8>(o, le)?))
    }
}

// ------------------------------------------------------------------------------------------------- inflate (gzip)

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    bit: u32,
    nbits: u32,
}
impl Bits<'_> {
    fn need(&mut self, n: u32) -> Result<(), ()> {
        while self.nbits < n {
            let b = *self.d.get(self.pos).ok_or(())?;
            self.pos += 1;
            self.bit |= u32::from(b) << self.nbits;
            self.nbits += 8;
        }
        Ok(())
    }
    fn get(&mut self, n: u32) -> Result<u32, ()> {
        if n == 0 {
            return Ok(0);
        }
        self.need(n)?;
        let v = self.bit & ((1u32 << n) - 1);
        self.bit >>= n;
        self.nbits -= n;
        Ok(v)
    }
}
struct Huff {
    count: [u16; 16],
    sym: Vec<u16>,
}
fn huff(lens: &[u8]) -> Huff {
    let mut count = [0u16; 16];
    for l in lens {
        if let Some(c) = count.get_mut(usize::from(*l)) {
            *c += 1;
        }
    }
    let mut offs = [0u16; 16];
    for i in 1..15 {
        offs[i + 1] = offs[i] + count[i];
    }
    let mut sym = vec![0u16; lens.len()];
    for (s, l) in lens.iter().enumerate() {
        if *l != 0 {
            let o = &mut offs[usize::from(*l)];
            if let Some(x) = sym.get_mut(usize::from(*o)) {
                *x = s as u16;
            }
            *o += 1;
        }
    }
    count[0] = 0;
    Huff { count, sym }
}
fn decode(b: &mut Bits, h: &Huff) -> Result<u16, ()> {
    let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
    for len in 1..16usize {
        code |= b.get(1)? as i32;
        let count = i32::from(h.count[len]);
        if code - count < first {
            return h.sym.get((index + (code - first)) as usize).copied().ok_or(());
        }
        index += count;
        first += count;
        first <<= 1;
        code <<= 1;
    }
    Err(())
}
const LBASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385,
    24577,
];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Raw deflate → (bytes, input bytes used). Err = damaged or cut short.
pub(crate) fn inflate_raw(d: &[u8], cap: usize) -> Result<(Vec<u8>, usize), ()> {
    let mut b = Bits { d, pos: 0, bit: 0, nbits: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = b.get(1)?;
        let ty = b.get(2)?;
        match ty {
            0 => {
                b.bit = 0;
                b.nbits = 0;
                let len = d.get(b.pos..b.pos + 4).ok_or(())?;
                let n = usize::from(u16::from_le_bytes([len[0], len[1]]));
                let nn = u16::from_le_bytes([len[2], len[3]]);
                if nn != !(n as u16) {
                    return Err(());
                }
                b.pos += 4;
                out.extend_from_slice(d.get(b.pos..b.pos + n).ok_or(())?);
                b.pos += n;
            }
            1 | 2 => {
                let (lh, dh) = if ty == 1 {
                    let mut l = [8u8; 288];
                    for (i, x) in l.iter_mut().enumerate() {
                        *x = if i < 144 {
                            8
                        } else if i < 256 {
                            9
                        } else if i < 280 {
                            7
                        } else {
                            8
                        };
                    }
                    (huff(&l), huff(&[5u8; 30]))
                } else {
                    let nlen = b.get(5)? as usize + 257;
                    let ndist = b.get(5)? as usize + 1;
                    let ncode = b.get(4)? as usize + 4;
                    if nlen > 286 || ndist > 30 {
                        return Err(());
                    }
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for o in ORDER.iter().take(ncode) {
                        cl[*o] = b.get(3)? as u8;
                    }
                    let ch = huff(&cl);
                    let mut lens = vec![0u8; nlen + ndist];
                    let mut i = 0;
                    while i < nlen + ndist {
                        let s = decode(&mut b, &ch)?;
                        if s < 16 {
                            lens[i] = s as u8;
                            i += 1;
                        } else {
                            let (v, rep) = match s {
                                16 => {
                                    if i == 0 {
                                        return Err(());
                                    }
                                    (lens[i - 1], 3 + b.get(2)? as usize)
                                }
                                17 => (0, 3 + b.get(3)? as usize),
                                _ => (0, 11 + b.get(7)? as usize),
                            };
                            if i + rep > nlen + ndist {
                                return Err(());
                            }
                            for _ in 0..rep {
                                lens[i] = v;
                                i += 1;
                            }
                        }
                    }
                    if lens[256] == 0 {
                        return Err(());
                    }
                    (huff(&lens[..nlen]), huff(&lens[nlen..]))
                };
                loop {
                    let s = decode(&mut b, &lh)?;
                    if s < 256 {
                        out.push(s as u8);
                    } else if s == 256 {
                        break;
                    } else {
                        let s = usize::from(s) - 257;
                        if s >= 29 {
                            return Err(());
                        }
                        let len = usize::from(LBASE[s]) + b.get(u32::from(LEXT[s]))? as usize;
                        let ds = usize::from(decode(&mut b, &dh)?);
                        if ds >= 30 {
                            return Err(());
                        }
                        let dist = usize::from(DBASE[ds]) + b.get(u32::from(DEXT[ds]))? as usize;
                        if dist > out.len() {
                            return Err(());
                        }
                        for _ in 0..len {
                            let v = out[out.len() - dist];
                            out.push(v);
                        }
                    }
                    if out.len() > cap {
                        return Err(());
                    }
                }
            }
            _ => return Err(()),
        }
        if out.len() > cap {
            return Err(());
        }
        if last == 1 {
            break;
        }
    }
    Ok((out, b.pos))
}
fn crc32(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for x in d {
        c ^= u32::from(*x);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}
/// `inflate(bytes, 'gzip')`: one gzip member to bytes. Any damage is a `TypeError`, as the stream API's.
pub fn inflate_gzip(d: &[u8]) -> Result<Vec<u8>, MfError> {
    let fail = || MfError::new("TypeError", "gzip stream rejected");
    if d.len() < 18 || d.first() != Some(&0x1f) || d.get(1) != Some(&0x8b) || d.get(2) != Some(&8) {
        return Err(fail());
    }
    let flg = d[3];
    if flg & 0xe0 != 0 {
        return Err(fail());
    }
    let mut p = 10usize;
    if flg & 4 != 0 {
        let n = usize::from(u16::from_le_bytes([*d.get(p).ok_or_else(fail)?, *d.get(p + 1).ok_or_else(fail)?]));
        p += 2 + n;
    }
    for bit in [8u8, 16] {
        if flg & bit != 0 {
            while *d.get(p).ok_or_else(fail)? != 0 {
                p += 1;
            }
            p += 1;
        }
    }
    if flg & 2 != 0 {
        p += 2;
    }
    let body = d.get(p..).ok_or_else(fail)?;
    let (out, used) = inflate_raw(body, LIM_BYTES * 2).map_err(|_| fail())?;
    let t = body.get(used..).ok_or_else(fail)?;
    if t.len() != 8 {
        return Err(fail());
    }
    let crc = u32::from_le_bytes([t[0], t[1], t[2], t[3]]);
    let isz = u32::from_le_bytes([t[4], t[5], t[6], t[7]]);
    if crc != crc32(&out) || isz != out.len() as u32 {
        return Err(fail());
    }
    if out.len() > LIM_BYTES * 2 {
        return Err(MfError::new("MeshFmtError", "This file inflates to far more than it should."));
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------- matrices

pub type M4 = [f64; 16];
/// `I4()`
pub fn i4() -> M4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}
/// `mmul(a, b)`: apply a first, then b (row-vector convention: p' = p·M)
pub fn mmul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[r * 4 + k] * b[k * 4 + c];
            }
            o[r * 4 + c] = s;
        }
    }
    o
}
/// `xform(m, x, y, z)`
pub fn xform(m: &M4, x: f64, y: f64, z: f64) -> [f64; 3] {
    [x * m[0] + y * m[4] + z * m[8] + m[12], x * m[1] + y * m[5] + z * m[9] + m[13], x * m[2] + y * m[6] + z * m[10] + m[14]]
}
/// `detOf(m)`
pub fn det_of(m: &M4) -> f64 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8]) + m[2] * (m[4] * m[9] - m[5] * m[8])
}
/// `applyMatrix(P, m)`
pub fn apply_matrix(p: &mut [f64], m: &M4) {
    let mut i = 0;
    while i + 2 < p.len() {
        let q = xform(m, p[i], p[i + 1], p[i + 2]);
        p[i] = q[0];
        p[i + 1] = q[1];
        p[i + 2] = q[2];
        i += 3;
    }
}
/// `flipFaces(counts, idx)`: reverse every face's winding
pub fn flip_faces(counts: &[i32], idx: &mut [i32]) {
    let mut s: i64 = 0;
    for &n in counts {
        let (mut a, mut b) = (s, s + i64::from(n) - 1);
        while a < b {
            if a >= 0 && b >= 0 && (b as usize) < idx.len() {
                idx.swap(a as usize, b as usize);
            }
            a += 1;
            b -= 1;
        }
        s += i64::from(n);
    }
}
/// `Tm(x, y, z)`
pub fn tm(x: f64, y: f64, z: f64) -> M4 {
    let mut m = i4();
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}
/// `Sm(x, y, z)`
pub fn sm(x: f64, y: f64, z: f64) -> M4 {
    let mut m = i4();
    m[0] = x;
    m[5] = y;
    m[10] = z;
    m
}
/// `Rm(ax, ay, az, ang)`: rotation about an axis
pub fn rm(ax: f64, ay: f64, az: f64, ang: f64) -> M4 {
    use crate::jsmath::JsMath;
    let h = crate::js::hypot3(ax, ay, az);
    let l = if h != 0.0 && !h.is_nan() { h } else { 1.0 };
    let (x, y, z) = (ax / l, ay / l, az / l);
    let (c, s) = (JsMath::jcos(ang), JsMath::jsin(ang));
    let t = 1.0 - c;
    [
        t * x * x + c,
        t * x * y + s * z,
        t * x * z - s * y,
        0.0,
        t * x * y - s * z,
        t * y * y + c,
        t * y * z + s * x,
        0.0,
        t * x * z + s * y,
        t * y * z - s * x,
        t * z * z + c,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

/// JS `Int32Array.from(numbers)` / `new Int32Array(...)[i] = n`: ToInt32
pub fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}

/// A mesh from growing arrays (`MeshBuilder`).
#[derive(Clone, Debug, Default)]
pub struct MeshBuilder {
    pub name: String,
    pub p: Vec<f64>,
    pub counts: Vec<f64>,
    pub idx: Vec<f64>,
    pub col: Option<Vec<f64>>,
    pub fcol: Option<Vec<f64>>,
}
impl MeshBuilder {
    pub fn new(name: &str) -> MeshBuilder {
        MeshBuilder { name: name.to_string(), ..Default::default() }
    }
    /// `v(x, y, z)` → the new vertex's index
    pub fn v(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.p.extend([x, y, z]);
        self.p.len() / 3 - 1
    }
    /// `f(ids, rgba)`: a face (fewer than 3 corners is dropped)
    pub fn f(&mut self, ids: &[f64], rgba: Option<&[f64; 4]>) {
        if ids.len() < 3 {
            return;
        }
        self.counts.push(ids.len() as f64);
        self.idx.extend_from_slice(ids);
        match rgba {
            Some(c) => {
                if self.fcol.is_none() {
                    let mut f = Vec::new();
                    for _ in 0..self.counts.len() - 1 {
                        f.extend([0.8, 0.8, 0.8, 1.0]);
                    }
                    self.fcol = Some(f);
                }
                if let Some(f) = &mut self.fcol {
                    f.extend_from_slice(c);
                }
            }
            None => {
                if let Some(f) = &mut self.fcol {
                    f.extend([0.8, 0.8, 0.8, 1.0]);
                }
            }
        }
    }
    /// `done(matrix)`: the mesh (None when it has no faces), moved by `matrix` (a mirror turns the faces round).
    pub fn done(&self, matrix: Option<&M4>) -> Option<MfMesh> {
        if self.counts.is_empty() {
            return None;
        }
        let mut m = MfMesh {
            name: self.name.clone(),
            p: self.p.clone(),
            counts: self.counts.iter().map(|x| to_i32(*x)).collect(),
            idx: self.idx.iter().map(|x| to_i32(*x)).collect(),
            colors: None,
            face_colors: None,
        };
        if let Some(f) = &self.fcol {
            m.face_colors = Some(f.iter().map(|x| *x as f32).collect());
        }
        if let Some(c) = &self.col {
            m.colors = Some(c.iter().map(|x| *x as f32).collect());
        }
        if let Some(mx) = matrix {
            apply_matrix(&mut m.p, mx);
            if det_of(mx) < 0.0 {
                flip_faces(&m.counts, &mut m.idx);
            }
        }
        Some(m)
    }
}

/// `sane(mesh, scene)`: every index inside, no NaN. Drops bad faces (counted). None = nothing left.
pub fn sane(mut mesh: MfMesh, scene: &mut MfScene) -> Option<MfMesh> {
    let nv = (mesh.p.len() / 3) as i64;
    let at = |v: &[i32], i: i64| -> Option<i32> { usize::try_from(i).ok().and_then(|k| v.get(k)).copied() };
    let mut bad_n = 0.0;
    let mut keep: Vec<usize> = Vec::new();
    let mut s: i64 = 0;
    for (f, &n) in mesh.counts.iter().enumerate() {
        let mut ok = n >= 3;
        let mut k = 0i64;
        while k < i64::from(n) && ok {
            // an index past the end is undefined: not inside
            if !at(&mesh.idx, s + k).is_some_and(|i| i64::from(i) >= 0 && i64::from(i) < nv) {
                ok = false;
            }
            k += 1;
        }
        if ok {
            keep.push(f);
        } else {
            bad_n += 1.0;
        }
        s += i64::from(n);
    }
    for x in mesh.p.iter_mut() {
        if !x.is_finite() {
            *x = 0.0;
        }
    }
    if bad_n == 0.0 {
        return Some(mesh);
    }
    note(scene, "faces that pointed outside the vertex list were left out", bad_n);
    let mut starts: Vec<i64> = Vec::with_capacity(mesh.counts.len());
    let mut s: i64 = 0;
    for &n in &mesh.counts {
        starts.push(s);
        s += i64::from(n);
    }
    let (mut cs, mut ix, mut fc) = (Vec::new(), Vec::new(), Vec::new());
    for &f in &keep {
        let n = mesh.counts.get(f).copied().unwrap_or(0);
        let st = starts.get(f).copied().unwrap_or(0);
        cs.push(n);
        for k in 0..i64::from(n) {
            ix.push(at(&mesh.idx, st + k).unwrap_or(0));
        }
        if let Some(fcs) = &mesh.face_colors {
            for k in 0..4 {
                fc.push(fcs.get(f * 4 + k).copied().unwrap_or(0.0));
            }
        }
    }
    mesh.counts = cs;
    mesh.idx = ix;
    if mesh.face_colors.is_some() {
        mesh.face_colors = Some(fc);
    }
    if mesh.counts.is_empty() { None } else { Some(mesh) }
}

/// `mergeMeshes(list, name, fallback)`: join meshes into one (face colours kept; a mesh without colours gets `fallback`).
pub fn merge_meshes(list: &[MfMesh], name: &str, fallback: [f64; 4]) -> MfMesh {
    let (mut nv, mut nf, mut nc) = (0usize, 0usize, 0usize);
    let (mut any_fc, mut any_vc) = (false, false);
    for m in list {
        nv += m.p.len() / 3;
        nf += m.counts.len();
        nc += m.idx.len();
        any_fc |= m.face_colors.is_some();
        any_vc |= m.colors.is_some();
    }
    let mut o =
        MfMesh { name: name.to_string(), p: vec![0.0; nv * 3], counts: vec![0; nf], idx: vec![0; nc], colors: None, face_colors: None };
    let mut fcs = if any_fc { Some(vec![0f32; nf * 4]) } else { None };
    let mut vcs = if any_vc && !any_fc { Some(vec![0f32; nv * 4]) } else { None };
    let (mut v, mut f, mut c) = (0usize, 0usize, 0usize);
    for m in list {
        let mv = m.p.len() / 3;
        for (i, x) in m.p.iter().enumerate() {
            if let Some(d) = o.p.get_mut(v * 3 + i) {
                *d = *x;
            }
        }
        for (i, x) in m.counts.iter().enumerate() {
            if let Some(d) = o.counts.get_mut(f + i) {
                *d = *x;
            }
        }
        for (i, x) in m.idx.iter().enumerate() {
            if let Some(d) = o.idx.get_mut(c + i) {
                *d = x.wrapping_add(v as i32);
            }
        }
        if let Some(fc) = fcs.as_mut() {
            for i in 0..m.counts.len() {
                for k in 0..4 {
                    let val = match &m.face_colors {
                        Some(src) => src.get(i * 4 + k).copied().unwrap_or(0.0),
                        None => fallback[k] as f32,
                    };
                    if let Some(d) = fc.get_mut((f + i) * 4 + k) {
                        *d = val;
                    }
                }
            }
        }
        if let Some(vc) = vcs.as_mut() {
            for i in 0..mv {
                for k in 0..4 {
                    let val = match &m.colors {
                        Some(src) => src.get(i * 4 + k).copied().unwrap_or(0.0),
                        None => fallback[k] as f32,
                    };
                    if let Some(d) = vc.get_mut((v + i) * 4 + k) {
                        *d = val;
                    }
                }
            }
        }
        v += mv;
        f += m.counts.len();
        c += m.idx.len();
    }
    o.face_colors = fcs;
    o.colors = vcs;
    o
}
