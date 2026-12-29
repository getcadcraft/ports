//! `io/3dm/util.js` and `io/3dm/archive.js` (cc-3dm): the error class and caps for untrusted files, and the `.3dm` file's
//! chunks and values read with every count, offset and size checked against the bytes the reader stands in. Layout from
//! openNURBS's binary archive, as the JavaScript describes it:
//!
//! * file = 32-byte start (`"3D Geometry File Format "` + the version right-aligned in 8 characters) then chunks;
//! * chunk = u32 typecode + a length (i32 before version 50, i64 from 50); typecode & SHORT: the "length" is the value and
//!   nothing follows; typecode & CRC: the body ends with 4 bytes of CRC-32 (not checked);
//! * numbers little-endian; strings = u32 count of UTF-16LE units including the closing 0; uuids = Data1 u32, Data2 u16,
//!   Data3 u16, Data4 8 bytes.

use std::cell::Cell;

use crate::dm3_import::msg;
use crate::inflate::inflate_zlib;

/// `ThreeDmError`: `code` is `not_3dm | damaged | too_big | unsupported`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreeDmError {
    pub code: &'static str,
    pub message: String,
}

impl ThreeDmError {
    pub fn new(code: &'static str) -> Self {
        let key = format!("ccdm.{code}");
        ThreeDmError { code, message: msg(&key, &[]) }
    }
    pub fn with(code: &'static str, message: String) -> Self {
        ThreeDmError { code, message }
    }
}

impl std::fmt::Display for ThreeDmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

pub type R<T> = Result<T, ThreeDmError>;

fn fills_of(fills: &[(&str, String)]) -> Vec<(String, String)> {
    fills.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}

/// `damaged(key, fills)`
pub fn damaged(key: &str, fills: &[(&str, String)]) -> ThreeDmError {
    let reason = msg(key, &fills_of(fills));
    ThreeDmError::with("damaged", msg("ccdm.damaged", &[("reason".to_string(), reason)]))
}
/// `tooBig(key, fills)`
pub fn too_big(key: &str, fills: &[(&str, String)]) -> ThreeDmError {
    let what = msg(key, &fills_of(fills));
    ThreeDmError::with("too_big", msg("ccdm.too_big", &[("what".to_string(), what)]))
}
/// `unsupported(key, fills)`
pub fn unsupported(key: &str, fills: &[(&str, String)]) -> ThreeDmError {
    let what = msg(key, &fills_of(fills));
    ThreeDmError::with("unsupported", msg("ccdm.unsupported", &[("what".to_string(), what)]))
}

/// `LIMITS`: caps for untrusted files (a caller may lower them through `opts.limits`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub file_bytes: f64,
    pub items: f64,
    pub unpacked: f64,
    pub depth: usize,
    pub objects: usize,
    pub triangles: f64,
}

pub const LIMITS: Limits = Limits {
    file_bytes: 2_147_483_648.0,
    items: 67_108_864.0,
    unpacked: 1_073_741_824.0,
    depth: 32,
    objects: 1 << 22,
    triangles: 33_554_432.0,
};

/// `TC`: the typecodes.
pub mod tc {
    pub const SHORT: u32 = 0x8000_0000;
    pub const CRC: u32 = 0x8000;
    pub const COMMENTBLOCK: u32 = 0x0000_0001;
    pub const ENDOFFILE: u32 = 0x0000_7fff;
    pub const ANONYMOUS: u32 = 0x4000_8000;
    pub const MODEL_ATTRIBUTES: u32 = 0x4000_8002;
    pub const MATERIAL_TABLE: u32 = 0x1000_0010;
    pub const LAYER_TABLE: u32 = 0x1000_0011;
    pub const OBJECT_TABLE: u32 = 0x1000_0013;
    pub const PROPERTIES_TABLE: u32 = 0x1000_0014;
    pub const SETTINGS_TABLE: u32 = 0x1000_0015;
    pub const IDEF_TABLE: u32 = 0x1000_0021;
    pub const ENDOFTABLE: u32 = 0xffff_ffff;
    pub const MATERIAL_RECORD: u32 = 0x2000_8040;
    pub const LAYER_RECORD: u32 = 0x2000_8050;
    pub const OBJECT_RECORD: u32 = 0x2000_8070;
    pub const IDEF_RECORD: u32 = 0x2000_8076;
    pub const UNITSANDTOLS: u32 = 0x2000_8031;
    pub const USER_TABLE: u32 = 0x1000_0017;
    pub const USER_TABLE_UUID: u32 = 0x2000_8080;
    pub const USER_RECORD: u32 = 0x2000_0081;
    pub const PROPERTIES_APPLICATION: u32 = 0x2000_8024;
    pub const OPENNURBS_VERSION: u32 = 0xa000_0026;
    pub const OBJECT_RECORD_TYPE: u32 = 0x8200_0071;
    pub const OBJECT_RECORD_ATTRIBUTES: u32 = 0x0200_8072;
    pub const OBJECT_RECORD_ATTRIBUTES_USERDATA: u32 = 0x0200_0073;
    pub const OBJECT_RECORD_END: u32 = 0x8200_007f;
    pub const CLASS: u32 = 0x0002_7ffa;
    pub const CLASS_UUID: u32 = 0x0002_fffb;
    pub const CLASS_DATA: u32 = 0x0002_fffc;
    pub const CLASS_USERDATA: u32 = 0x0002_7ffd;
    pub const CLASS_USERDATA_HEADER: u32 = 0x0002_fff9;
    pub const CLASS_END: u32 = 0x8002_7fff;
    pub const COMPRESSED_BUFFER: u32 = 0x0002_8100;
}

const MAGIC: &[u8] = b"3D Geometry File Format ";

/// `tcHex(tc)` / the JavaScript's `hex(tc, 8)`.
pub fn tc_hex(t: u32) -> String {
    format!("{t:08x}")
}

/// `new Archive(bytes)`: the file's version and (once the properties table is read) the openNURBS version it was written with.
#[derive(Debug)]
pub struct Archive<'a> {
    pub bytes: &'a [u8],
    pub version: i64,
    /// 4 before version 50, else 8
    pub len_size: u8,
    pub on_version: Cell<i64>,
}

impl<'a> Archive<'a> {
    pub fn new(bytes: &'a [u8]) -> R<Archive<'a>> {
        if bytes.len() < 32 || &bytes[..24] != MAGIC {
            return Err(ThreeDmError::new("not_3dm"));
        }
        let ver: String = bytes[24..32].iter().map(|b| char::from(*b)).collect();
        let ver = crate::dm3_archive::js_trim(&ver);
        if ver.is_empty() || ver.len() > 3 || !ver.bytes().all(|b| b.is_ascii_digit()) {
            return Err(damaged("ccdm.damaged.header", &[]));
        }
        let version: i64 = ver.parse().unwrap_or(0);
        Ok(Archive { bytes, version, len_size: if version < 50 { 4 } else { 8 }, on_version: Cell::new(0) })
    }
    pub fn reader(&self) -> Reader<'_> {
        Reader { ar: self, pos: 32, end: self.bytes.len() }
    }
}

fn js_trim(s: &str) -> &str {
    cc_m3d::js::trim(s)
}

/// A chunk header: the body stays unread.
#[derive(Clone, Copy, Debug)]
pub struct Chunk {
    pub tc: u32,
    /// the value of a short chunk
    pub value: i64,
    pub len: i64,
    pub start: usize,
    pub end: usize,
    pub short: bool,
    pub crc: bool,
}

/// `Reader`: reads values from `pos` to `end` of the archive's bytes.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    pub ar: &'a Archive<'a>,
    pub pos: usize,
    pub end: usize,
}

impl<'a> Reader<'a> {
    pub fn need(&self, n: usize) -> R<()> {
        if self.pos.checked_add(n).is_none_or(|e| e > self.end) {
            return Err(damaged("ccdm.damaged.short", &[]));
        }
        Ok(())
    }
    pub fn at_end(&self) -> bool {
        self.pos >= self.end
    }
    pub fn left(&self) -> usize {
        self.end.saturating_sub(self.pos)
    }
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        self.need(n)?;
        let s = self.ar.bytes.get(self.pos..self.pos + n).ok_or_else(|| damaged("ccdm.damaged.short", &[]))?;
        self.pos += n;
        Ok(s)
    }
    pub fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn bool(&mut self) -> R<bool> {
        Ok(self.u8()? != 0)
    }
    pub fn i16(&mut self) -> R<i16> {
        let b = self.take(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u16(&mut self) -> R<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn i32(&mut self) -> R<i32> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn u32(&mut self) -> R<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn i64(&mut self) -> R<i64> {
        let b = self.take(8)?;
        let lo = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let hi = i32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        Ok(i64::from(hi) * 4_294_967_296 + i64::from(lo))
    }
    pub fn f64(&mut self) -> R<f64> {
        let b = self.take(8)?;
        Ok(f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    pub fn f32(&mut self) -> R<f32> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn f64s(&mut self, n: i64) -> R<Vec<f64>> {
        let n = self.count(n, 8)?;
        let mut a = Vec::with_capacity(n);
        for _ in 0..n {
            a.push(self.f64()?);
        }
        Ok(a)
    }
    pub fn i32s(&mut self, n: i64) -> R<Vec<i32>> {
        let n = self.count(n, 4)?;
        let mut a = Vec::with_capacity(n);
        for _ in 0..n {
            a.push(self.i32()?);
        }
        Ok(a)
    }
    pub fn point(&mut self) -> R<[f64; 3]> {
        Ok([self.f64()?, self.f64()?, self.f64()?])
    }
    pub fn interval(&mut self) -> R<[f64; 2]> {
        Ok([self.f64()?, self.f64()?])
    }
    pub fn bbox(&mut self) -> R<[[f64; 3]; 2]> {
        Ok([self.point()?, self.point()?])
    }
    /// row-major, as written
    pub fn xform(&mut self) -> R<Vec<f64>> {
        let mut m = Vec::with_capacity(16);
        for _ in 0..16 {
            m.push(self.f64()?);
        }
        Ok(m)
    }
    pub fn plane(&mut self) -> R<Plane> {
        let o = self.point()?;
        let x = self.point()?;
        let y = self.point()?;
        let z = self.point()?;
        self.f64s(4)?;
        Ok(Plane { o, x, y, z })
    }
    /// A count about to be read: never more items than the bytes left can hold (`size` bytes each at least).
    pub fn count(&self, n: i64, size: i64) -> R<usize> {
        if n < 0 {
            return Err(damaged("ccdm.damaged.count", &[]));
        }
        if (n as f64) * (size as f64) > self.left() as f64 {
            return Err(damaged("ccdm.damaged.count", &[]));
        }
        if (n as f64) > LIMITS.items {
            return Err(too_big("ccdm.too_big.count", &[("n", n.to_string())]));
        }
        Ok(n as usize)
    }
    pub fn uuid(&mut self) -> R<String> {
        let b = self.take(16)?;
        let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let d2 = u16::from_le_bytes([b[4], b[5]]);
        let d3 = u16::from_le_bytes([b[6], b[7]]);
        let mut s = format!("{d1:08x}-{d2:04x}-{d3:04x}-");
        for (i, x) in b[8..16].iter().enumerate() {
            s.push_str(&format!("{x:02x}"));
            if i == 1 {
                s.push('-');
            }
        }
        Ok(s.to_uppercase())
    }
    /// ON_wString: u32 count of UTF-16 units including the closing 0 (0 = empty).
    pub fn wstring(&mut self) -> R<String> {
        let n = self.u32()?;
        if n == 0 {
            return Ok(String::new());
        }
        let n = self.count(i64::from(n), 2)?;
        let b = self.take(n * 2)?;
        let mut units: Vec<u16> = (0..n).map(|i| u16::from_le_bytes([b[2 * i], b[2 * i + 1]])).collect();
        // TextDecoder('utf-16le') drops a leading byte order mark
        if units.first() == Some(&0xfeff) {
            units.remove(0);
        }
        let s = String::from_utf16_lossy(&units);
        Ok(s.trim_end_matches('\0').to_string())
    }
    /// ON_String (8-bit): u32 count including the closing 0.
    pub fn string(&mut self) -> R<String> {
        let n = self.u32()?;
        if n == 0 {
            return Ok(String::new());
        }
        let n = self.count(i64::from(n), 1)?;
        let b = self.take(n)?;
        let s: String = b.iter().map(|c| char::from(*c)).collect();
        Ok(s.trim_end_matches('\0').to_string())
    }
    pub fn int_array(&mut self) -> R<Vec<i32>> {
        let n = self.i32()?;
        if n <= 0 {
            return Ok(Vec::new());
        }
        let n = self.count(i64::from(n), 4)?;
        self.i32s(n as i64)
    }
    pub fn double_array(&mut self) -> R<Vec<f64>> {
        let n = self.i32()?;
        if n <= 0 {
            return Ok(Vec::new());
        }
        let n = self.count(i64::from(n), 8)?;
        self.f64s(n as i64)
    }
    pub fn uuid_array(&mut self) -> R<Vec<String>> {
        let n = self.i32()?;
        let mut a = Vec::new();
        if n > 0 {
            self.count(i64::from(n), 16)?;
            for _ in 0..n {
                a.push(self.uuid()?);
            }
        }
        Ok(a)
    }

    /// The next chunk's header. The body stays unread.
    pub fn chunk(&mut self) -> R<Chunk> {
        let t = self.u32()?;
        let short = t & tc::SHORT != 0;
        let len: i64 = if self.ar.len_size == 8 {
            self.i64()?
        } else if short {
            i64::from(self.u32()?)
        } else {
            i64::from(self.i32()?)
        };
        if short {
            return Ok(Chunk { tc: t, value: len, len: 0, start: self.pos, end: self.pos, short: true, crc: false });
        }
        let room = (self.end as i64) - (self.pos as i64);
        if len < 0 || len > room {
            return Err(damaged("ccdm.damaged.chunk", &[("tc", tc_hex(t))]));
        }
        Ok(Chunk { tc: t, value: 0, len, start: self.pos, end: self.pos + len as usize, short: false, crc: t & tc::CRC != 0 })
    }
    /// A reader over a chunk's body (without its CRC); the parent moves past the chunk.
    pub fn sub(&mut self, c: &Chunk) -> Reader<'a> {
        self.pos = c.end;
        let end = if c.crc && c.end - c.start >= 4 { c.end - 4 } else { c.end };
        Reader { ar: self.ar, pos: c.start, end }
    }
    /// Expect a chunk of this typecode and read into it.
    pub fn expect(&mut self, t: u32) -> R<Chunk> {
        let c = self.chunk()?;
        if c.tc != t {
            return Err(damaged("ccdm.damaged.layout", &[("tc", tc_hex(c.tc))]));
        }
        Ok(c)
    }
    /// Skip the next chunk whole.
    pub fn skip_chunk(&mut self) -> R<Chunk> {
        let c = self.chunk()?;
        self.pos = c.end;
        Ok(c)
    }
    /// Peek at the next chunk's typecode without moving (-1 when fewer than 4 bytes are left).
    pub fn peek_tc(&self) -> i64 {
        if self.left() < 4 {
            return -1;
        }
        match self.ar.bytes.get(self.pos..self.pos + 4) {
            Some(b) => i64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            None => -1,
        }
    }
    /// ReadCompressedBufferSize + ReadCompressedBuffer (see archive.js); `None` for an empty buffer.
    pub fn compressed(&mut self, want: Option<f64>) -> R<Option<Vec<u8>>> {
        let size = self.u32()?;
        if size == 0 {
            return Ok(None);
        }
        if let Some(w) = want {
            if f64::from(size) != w {
                return Err(damaged("ccdm.damaged.zip", &[]));
            }
        }
        if f64::from(size) > LIMITS.unpacked {
            return Err(too_big("ccdm.too_big.count", &[("n", size.to_string())]));
        }
        self.u32()?;
        let method = self.u8()?;
        let size = size as usize;
        if method == 0 {
            self.need(size)?;
            let b = self.ar.bytes.get(self.pos..self.pos + size).ok_or_else(|| damaged("ccdm.damaged.short", &[]))?.to_vec();
            self.pos += size;
            return Ok(Some(b));
        }
        if method != 1 {
            return Err(damaged("ccdm.damaged.zip", &[]));
        }
        let c = self.chunk()?;
        if c.tc != tc::ANONYMOUS || c.len <= 4 {
            return Err(damaged("ccdm.damaged.zip", &[]));
        }
        self.pos = c.end;
        let src = self.ar.bytes.get(c.start..c.end - 4).ok_or_else(|| damaged("ccdm.damaged.zip", &[]))?;
        match inflate_zlib(src, size) {
            Ok(v) => Ok(Some(v)),
            Err(_) => Err(damaged("ccdm.damaged.zip", &[])),
        }
    }
    /// Read3dmChunkVersion: one byte, major in the high nibble.
    pub fn versioned(&mut self) -> R<(u8, u8)> {
        let v = self.u8()?;
        Ok((v >> 4, v & 15))
    }
    /// BeginRead3dmChunk(typecode, &major, &minor): an anonymous chunk starting with i32 major, i32 minor.
    pub fn versioned_chunk(&mut self, t: u32) -> R<(Reader<'a>, i32, i32)> {
        let c = self.expect(t)?;
        let mut r = self.sub(&c);
        let major = r.i32()?;
        let minor = r.i32()?;
        Ok((r, major, minor))
    }
}

/// An ON_Plane: origin and the three axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub o: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub z: [f64; 3],
}
