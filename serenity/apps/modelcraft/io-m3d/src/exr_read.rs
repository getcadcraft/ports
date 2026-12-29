//! exr/exr.js (the reader) with the reader/limit parts of exr/util.js and the cc-exr messages it says: OpenEXR files (one part
//! or many, scanline or tiled; none, RLE, ZIPS, ZIP, PIZ, PXR24, B44, B44A) into channel planes. Ported from
//! `modelcraft-v0.17.0/app/exr/exr.js`: `read_exr` (with `readAttr`, `readHeader`, `setupPart`, `blockRows`, `unpackBlock`,
//! `rleDecode`, `undoPredictor`, `pxr24Decode`, `b44Decode`, `b44Unpack14`, `b44LogTable`, `planesToPacked`, `storeBlock`,
//! `chunkKeyAt`, `publicPart`), `is_exr`, `layers_of`, `rgba_of`, `utf8_bytes`. The writer is `cc_m3d::exr_write`; PIZ is
//! `cc_m3d::exr_piz`; zlib is [`crate::inflate`].
//!
//! Where it differs: the text of an error the JS runtime itself raises (a `TypeError` on a damaged chunk) is not reproduced;
//! the English `ccexr.*` sentences are the catalog's English source, the page's i18n catalog is not consulted.

use std::collections::HashMap;

use cc_m3d::exr_piz::{PizPlaneMut, piz_decode};
use cc_m3d::exr_util::{float_to_half, half_table};
use cc_m3d::js;
use serde_json::{Map, Value, json};

use crate::inflate::inflate_zlib;

pub const COMPRESSIONS: [&str; 14] =
    ["none", "rle", "zips", "zip", "piz", "pxr24", "b44", "b44a", "dwaa", "dwab", "htj2k256", "htj2k32", "lj2k", "zstd"];
const LEVEL_MODES: [&str; 3] = ["one", "mipmap", "ripmap"];
const LINE_ORDERS: [&str; 3] = ["increasing", "decreasing", "random"];
const PIXEL: [&str; 3] = ["uint", "half", "float"];

fn lines_of(c: &str) -> Option<i64> {
    Some(match c {
        "none" | "rle" | "zips" | "zstd" => 1,
        "zip" | "pxr24" => 16,
        "piz" | "b44" | "b44a" | "htj2k32" | "dwaa" => 32,
        "dwab" | "htj2k256" | "lj2k" => 256,
        _ => return None,
    })
}
fn reads(c: &str) -> bool {
    matches!(c, "none" | "rle" | "zips" | "zip" | "piz" | "pxr24" | "b44" | "b44a")
}

/// `LIMITS`: caps on untrusted input.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub pixels: f64,
    pub samples: f64,
    pub channels: usize,
    pub attributes: usize,
    pub attribute_bytes: f64,
    pub chunk_bytes: f64,
    pub parts: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Limits {
            pixels: (1u64 << 28) as f64,
            samples: (1u64 << 29) as f64,
            channels: 1024,
            attributes: 4096,
            attribute_bytes: (1u64 << 26) as f64,
            chunk_bytes: (1u64 << 30) as f64,
            parts: 1024,
        }
    }
}

/// `ExrError(code, message)`.
#[derive(Clone, Debug, PartialEq)]
pub struct ExrError {
    pub code: String,
    pub message: String,
}
type Res<T> = Result<T, ExrError>;

fn text(key: &str) -> &'static str {
    match key {
        "ccexr.not_exr" => "This is not an OpenEXR image.",
        "ccexr.damaged" => "This EXR image is damaged: {reason}.",
        "ccexr.too_big" => "This EXR image is larger than CadCraft reads ({what}).",
        "ccexr.unsupported" => "This EXR image uses something CadCraft does not read yet: {what}.",
        "ccexr.unsupported.version" => "file format version {version}",
        "ccexr.unsupported.deep" => "deep data",
        "ccexr.unsupported.compression" => "{name} compression",
        "ccexr.unsupported.tiled_sampling" => "subsampled channels in a tiled image",
        "ccexr.damaged.header_end" => "its header has no end",
        "ccexr.damaged.attribute" => "the attribute \"{name}\" is cut short or has the wrong size",
        "ccexr.damaged.required" => "the required attribute \"{name}\" is missing",
        "ccexr.damaged.window" => "its data window is impossible",
        "ccexr.damaged.channels" => "its channel list is broken",
        "ccexr.damaged.no_channels" => "it has no channels",
        "ccexr.damaged.offsets" => "its chunk table runs past the end of the file",
        "ccexr.damaged.chunk" => "a block of pixels does not unpack ({why})",
        "ccexr.damaged.parts" => "its list of parts is broken",
        "ccexr.too_big.pixels" => "{n} million pixels",
        "ccexr.too_big.channels" => "{n} channels",
        "ccexr.too_big.attributes" => "more than {n} attributes",
        "ccexr.note.missing_chunks" => "{n} blocks of pixels are missing or damaged; they are left black.",
        "ccexr.note.rebuilt_offsets" => "The chunk table was damaged; the blocks were found by reading through the file.",
        "ccexr.note.levels" => "Only the full-size level of this {kind} image is read.",
        "ccexr.hdr.not_hdr" => "This is not a Radiance HDR (.hdr) image.",
        "ccexr.hdr.damaged" => "This HDR image is damaged: {reason}.",
        "ccexr.hdr.format" => "it is not in the RGBE format (it says {format})",
        "ccexr.hdr.size" => "its size line is missing or impossible",
        "ccexr.hdr.short" => "it ends before the last row of pixels",
        "ccexr.hdr.run" => "a row of pixels does not unpack",
        "ccexr.hdr.too_big" => "This HDR image is larger than CadCraft reads ({n} million pixels).",
        _ => "",
    }
}
/// `msg(key, fills)`: the English sentence with `{name}` fills.
pub fn msg(key: &str, fills: &[(&str, String)]) -> String {
    let mut s = text(key).to_string();
    if s.is_empty() {
        return key.to_string();
    }
    for (k, v) in fills {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}
fn damaged(reason: String) -> ExrError {
    ExrError { code: "damaged".into(), message: msg("ccexr.damaged", &[("reason", reason)]) }
}
fn too_big(what: String) -> ExrError {
    ExrError { code: "too_big".into(), message: msg("ccexr.too_big", &[("what", what)]) }
}
fn unsupported(what: String) -> ExrError {
    ExrError { code: "unsupported".into(), message: msg("ccexr.unsupported", &[("what", what)]) }
}
fn n_str(x: f64) -> String {
    js::num_str(x)
}

/// `utf8Bytes(s)`.
pub fn utf8_bytes(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}
fn utf8(b: &[u8]) -> String {
    let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b);
    String::from_utf8_lossy(b).into_owned()
}

/// `isExr(bytes)`.
pub fn is_exr(b: &[u8]) -> bool {
    b.len() >= 8 && b[0] == 0x76 && b[1] == 0x2f && b[2] == 0x31 && b[3] == 0x01
}

// ---------------------------------------------------------------- the bounds-checked reader (util.js Reader)

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
    end: usize,
}
impl<'a> Reader<'a> {
    fn left(&self) -> usize {
        self.end.saturating_sub(self.pos)
    }
    fn need(&self, n: usize, why: &str) -> Res<()> {
        if self.pos + n > self.end { Err(damaged(why.to_string())) } else { Ok(()) }
    }
    fn arr<const N: usize>(&mut self, why: &str) -> Res<[u8; N]> {
        self.need(N, why)?;
        let mut a = [0u8; N];
        a.copy_from_slice(self.b.get(self.pos..self.pos + N).ok_or_else(|| damaged(why.to_string()))?);
        self.pos += N;
        Ok(a)
    }
    fn u8(&mut self, why: &str) -> Res<u8> {
        Ok(self.arr::<1>(why)?[0])
    }
    fn i32(&mut self, why: &str) -> Res<i32> {
        Ok(i32::from_le_bytes(self.arr::<4>(why)?))
    }
    fn u32(&mut self, why: &str) -> Res<u32> {
        Ok(u32::from_le_bytes(self.arr::<4>(why)?))
    }
    fn f32(&mut self, why: &str) -> Res<f32> {
        Ok(f32::from_le_bytes(self.arr::<4>(why)?))
    }
    fn f64(&mut self, why: &str) -> Res<f64> {
        Ok(f64::from_le_bytes(self.arr::<8>(why)?))
    }
    fn u64(&mut self, why: &str) -> Res<f64> {
        let a = self.arr::<8>(why)?;
        let lo = u32::from_le_bytes([a[0], a[1], a[2], a[3]]);
        let hi = u32::from_le_bytes([a[4], a[5], a[6], a[7]]);
        Ok(if hi >= 0x200000 { f64::INFINITY } else { hi as f64 * 4294967296.0 + lo as f64 })
    }
    fn bytes(&mut self, n: usize, why: &str) -> Res<&'a [u8]> {
        self.need(n, why)?;
        let v = self.b.get(self.pos..self.pos + n).ok_or_else(|| damaged(why.to_string()))?;
        self.pos += n;
        Ok(v)
    }
    fn cstr(&mut self, max: usize, why: &str) -> Res<String> {
        let start = self.pos;
        let stop = self.end.min(start + max + 1);
        let mut i = start;
        while i < stop && self.b.get(i).copied().unwrap_or(0) != 0 {
            i += 1;
        }
        if i >= stop {
            return Err(damaged(why.to_string()));
        }
        self.pos = i + 1;
        Ok(utf8(self.b.get(start..i).unwrap_or(&[])))
    }
}

// ---------------------------------------------------------------- attributes

fn jf(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}

fn read_attr(ty: &str, r: &mut Reader, size: usize, name: &str) -> Res<Value> {
    let why = msg("ccexr.damaged.attribute", &[("name", name.to_string())]);
    let end = r.pos + size;
    let mut f = |r: &mut Reader, n: usize| -> Res<Vec<Value>> { (0..n).map(|_| Ok(jf(r.f32(&why)? as f64))).collect() };
    let ints = |r: &mut Reader, n: usize| -> Res<Vec<Value>> { (0..n).map(|_| Ok(json!(r.i32(&why)?))).collect() };
    let v: Value = match ty {
        "box2i" => {
            let a = ints(r, 4)?;
            json!({ "xMin": a[0], "yMin": a[1], "xMax": a[2], "yMax": a[3] })
        }
        "box2f" => {
            let a = f(r, 4)?;
            json!({ "xMin": a[0], "yMin": a[1], "xMax": a[2], "yMax": a[3] })
        }
        "chlist" => {
            let mut v = Vec::new();
            loop {
                if r.pos >= end {
                    return Err(damaged(msg("ccexr.damaged.channels", &[])));
                }
                if r.b.get(r.pos).copied() == Some(0) {
                    r.pos += 1;
                    break;
                }
                let cname = r.cstr(255.min(end - r.pos), &msg("ccexr.damaged.channels", &[]))?;
                let pt = r.i32(&why)?;
                let p_linear = r.u8(&why)?;
                r.bytes(3, &why)?;
                let xs = r.i32(&why)?;
                let ys = r.i32(&why)?;
                let Some(pix) = usize::try_from(pt).ok().and_then(|p| PIXEL.get(p)) else {
                    return Err(damaged(msg("ccexr.damaged.channels", &[])));
                };
                if xs < 1 || ys < 1 {
                    return Err(damaged(msg("ccexr.damaged.channels", &[])));
                }
                v.push(json!({ "name": cname, "type": pix, "pLinear": p_linear, "xSampling": xs, "ySampling": ys }));
                if v.len() > Limits::default().channels {
                    return Err(too_big(msg("ccexr.too_big.channels", &[("n", v.len().to_string())])));
                }
            }
            Value::Array(v)
        }
        "chromaticities" => {
            let a = f(r, 8)?;
            json!({ "red": [a[0], a[1]], "green": [a[2], a[3]], "blue": [a[4], a[5]], "white": [a[6], a[7]] })
        }
        "compression" => {
            let c = r.u8(&why)? as usize;
            json!(COMPRESSIONS.get(c).map_or(format!("unknown-{c}"), |s| s.to_string()))
        }
        "double" => jf(r.f64(&why)?),
        "envmap" => json!(["latlong", "cube"].get(r.u8(&why)? as usize).copied().unwrap_or("unknown")),
        "float" => jf(r.f32(&why)? as f64),
        "int" => json!(r.i32(&why)?),
        "lineOrder" => json!(LINE_ORDERS.get(r.u8(&why)? as usize).copied().unwrap_or("unknown")),
        "m33f" => Value::Array(f(r, 9)?),
        "m44f" => Value::Array(f(r, 16)?),
        "rational" => json!([r.i32(&why)?, r.u32(&why)?]),
        "string" => json!(utf8(r.bytes(size, &why)?)),
        "stringvector" => {
            let mut v = Vec::new();
            while r.pos < end {
                let n = r.i32(&why)?;
                if n < 0 || r.pos + n as usize > end {
                    return Err(damaged(why.clone()));
                }
                v.push(json!(utf8(r.bytes(n as usize, &why)?)));
            }
            Value::Array(v)
        }
        "floatvector" => Value::Array(f(r, size >> 2)?),
        "tiledesc" => {
            let xs = r.u32(&why)?;
            let ys = r.u32(&why)?;
            let mode = r.u8(&why)?;
            json!({ "xSize": xs, "ySize": ys, "levelMode": LEVEL_MODES.get((mode & 15) as usize).copied().unwrap_or("unknown"),
                "roundingMode": if mode >> 4 != 0 { "up" } else { "down" } })
        }
        "timecode" => json!([r.u32(&why)?, r.u32(&why)?]),
        "keycode" => Value::Array(ints(r, 7)?),
        "v2i" => Value::Array(ints(r, 2)?),
        "v2f" => Value::Array(f(r, 2)?),
        "v3i" => Value::Array(ints(r, 3)?),
        "v3f" => Value::Array(f(r, 3)?),
        "v2d" => Value::Array(vec![jf(r.f64(&why)?), jf(r.f64(&why)?)]),
        "v3d" => Value::Array(vec![jf(r.f64(&why)?), jf(r.f64(&why)?), jf(r.f64(&why)?)]),
        "preview" => {
            let w = r.u32(&why)?;
            let h = r.u32(&why)?;
            if w as f64 * h as f64 * 4.0 != size as f64 - 8.0 {
                return Err(damaged(why.clone()));
            }
            let rgba = r.bytes(size - 8, &why)?;
            json!({ "width": w, "height": h, "rgba": rgba })
        }
        other => json!({ "type": other, "bytes": r.bytes(size, &why)? }),
    };
    if r.pos != end {
        return Err(damaged(why));
    }
    Ok(v)
}

struct Header {
    header: Map<String, Value>,
    types: HashMap<String, String>,
}

fn read_header(r: &mut Reader, long_names: bool, limits: &Limits) -> Res<Header> {
    let max = if long_names { 255 } else { 31 };
    let mut header = Map::new();
    let mut types = HashMap::new();
    let mut n = 0usize;
    loop {
        if r.pos >= r.end {
            return Err(damaged(msg("ccexr.damaged.header_end", &[])));
        }
        if r.b.get(r.pos).copied() == Some(0) {
            r.pos += 1;
            break;
        }
        let name = r.cstr(max, &msg("ccexr.damaged.header_end", &[]))?;
        let aw = msg("ccexr.damaged.attribute", &[("name", name.clone())]);
        let ty = r.cstr(max, &aw)?;
        let size = r.i32(&aw)?;
        if size < 0 || size as f64 > limits.attribute_bytes || size as usize > r.left() {
            return Err(damaged(aw));
        }
        let mut sub = Reader { b: r.b, pos: r.pos, end: r.pos + size as usize };
        let v = read_attr(&ty, &mut sub, size as usize, &name)?;
        header.insert(name.clone(), v);
        types.insert(name, ty);
        r.pos += size as usize;
        n += 1;
        if n > limits.attributes {
            return Err(too_big(msg("ccexr.too_big.attributes", &[("n", limits.attributes.to_string())])));
        }
    }
    Ok(Header { header, types })
}

// ---------------------------------------------------------------- geometry of a part

fn samples_in(lo: i64, hi: i64, s: i64) -> i64 {
    if hi < lo { 0 } else { hi.div_euclid(s) - (lo - 1).div_euclid(s) }
}
fn modp(a: i64, s: i64) -> i64 {
    a.rem_euclid(s)
}
fn floor_log2(mut x: f64) -> i64 {
    let mut y = 0;
    while x > 1.0 {
        x = (x / 2.0).floor();
        y += 1;
    }
    y
}
fn ceil_log2(x: f64) -> i64 {
    let f = floor_log2(x);
    if 2f64.powi(f as i32) < x { f + 1 } else { f }
}
fn level_size(size: f64, l: i64, up: bool) -> f64 {
    let d = 2f64.powi(l as i32);
    js::max(1.0, if up { (size / d).ceil() } else { (size / d).floor() })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PixType {
    Uint,
    Half,
    Float,
}
impl PixType {
    fn size(self) -> usize {
        match self {
            PixType::Half => 2,
            _ => 4,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            PixType::Uint => "uint",
            PixType::Half => "half",
            PixType::Float => "float",
        }
    }
}

/// The samples of a channel: half and float as f32, uint as u32.
#[derive(Clone, Debug, PartialEq)]
pub enum Samples {
    F32(Vec<f32>),
    U32(Vec<u32>),
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub name: String,
    pub ty: PixType,
    pub x_sampling: i64,
    pub y_sampling: i64,
    pub p_linear: u8,
    pub width: i64,
    pub height: i64,
    /// None until read (and for a part that was not asked for).
    pub data: Option<Samples>,
    y0: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub x_min: i64,
    pub y_min: i64,
    pub x_max: i64,
    pub y_max: i64,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub index: usize,
    pub name: Value,
    pub ty: String,
    pub width: i64,
    pub height: i64,
    pub data_window: Window,
    pub display_window: Value,
    pub compression: String,
    pub line_order: Value,
    pub tiles: Option<Value>,
    pub header: Map<String, Value>,
    pub types: HashMap<String, String>,
    pub channels: Vec<Channel>,
    pub missing: i64,
    chunk_count: f64,
    lines_per_chunk: i64,
    tiles_x: i64,
    tiles_y: i64,
    table_length: f64,
}

fn win_of(v: &Value) -> Window {
    let g = |k: &str| v[k].as_i64().unwrap_or(0);
    Window { x_min: g("xMin"), y_min: g("yMin"), x_max: g("xMax"), y_max: g("yMax") }
}

fn setup_part(h: &Header, version: u32, limits: &Limits, index: usize) -> Res<Part> {
    let (header, types) = (&h.header, &h.types);
    for k in ["channels", "compression", "dataWindow", "displayWindow", "lineOrder"] {
        if !header.contains_key(k) {
            return Err(damaged(msg("ccexr.damaged.required", &[("name", k.to_string())])));
        }
    }
    let ty_is = |k: &str, t: &str| types.get(k).map(String::as_str) == Some(t);
    if !ty_is("channels", "chlist")
        || !ty_is("dataWindow", "box2i")
        || !ty_is("compression", "compression")
        || !ty_is("lineOrder", "lineOrder")
    {
        let name = if !ty_is("channels", "chlist") {
            "channels"
        } else if !ty_is("dataWindow", "box2i") {
            "dataWindow"
        } else if !ty_is("compression", "compression") {
            "compression"
        } else {
            "lineOrder"
        };
        return Err(damaged(msg("ccexr.damaged.required", &[("name", name.to_string())])));
    }
    let dw = win_of(&header["dataWindow"]);
    let width = dw.x_max - dw.x_min + 1;
    let height = dw.y_max - dw.y_min + 1;
    if !(width >= 1 && height >= 1) || width > (1 << 30) || height > (1 << 30) {
        return Err(damaged(msg("ccexr.damaged.window", &[])));
    }
    if (width * height) as f64 > limits.pixels {
        return Err(too_big(msg("ccexr.too_big.pixels", &[("n", n_str(js::round((width * height) as f64 / 1e6)))])));
    }
    let ty = match header.get("type") {
        Some(Value::String(s)) => s.clone(),
        _ => if version & 0x200 != 0 { "tiledimage" } else { "scanlineimage" }.to_string(),
    };
    if ty == "deepscanline" || ty == "deeptile" || version & 0x800 != 0 {
        return Err(unsupported(msg("ccexr.unsupported.deep", &[])));
    }
    let tiled = ty == "tiledimage";
    let compression = header["compression"].as_str().unwrap_or("").to_string();
    if !reads(&compression) {
        return Err(unsupported(msg("ccexr.unsupported.compression", &[("name", compression.to_uppercase())])));
    }
    let chl = header["channels"].as_array().cloned().unwrap_or_default();
    if chl.is_empty() {
        return Err(damaged(msg("ccexr.damaged.no_channels", &[])));
    }
    let mut samples = 0i64;
    let mut channels = Vec::new();
    for c in &chl {
        let (xs, ys) = (c["xSampling"].as_i64().unwrap_or(1), c["ySampling"].as_i64().unwrap_or(1));
        let cw = samples_in(dw.x_min, dw.x_max, xs);
        let ch = samples_in(dw.y_min, dw.y_max, ys);
        samples += cw * ch;
        if tiled && (xs != 1 || ys != 1) {
            return Err(unsupported(msg("ccexr.unsupported.tiled_sampling", &[])));
        }
        let ty = match c["type"].as_str() {
            Some("half") => PixType::Half,
            Some("float") => PixType::Float,
            _ => PixType::Uint,
        };
        channels.push(Channel {
            name: c["name"].as_str().unwrap_or("").to_string(),
            ty,
            x_sampling: xs,
            y_sampling: ys,
            p_linear: c["pLinear"].as_u64().unwrap_or(0) as u8,
            width: cw,
            height: ch,
            data: None,
            y0: dw.y_min + modp(-dw.y_min, ys),
        });
    }
    if samples as f64 > limits.samples {
        return Err(too_big(msg("ccexr.too_big.pixels", &[("n", n_str(js::round(samples as f64 / 1e6)))])));
    }
    let mut part = Part {
        index,
        name: header.get("name").cloned().unwrap_or(Value::Null),
        ty,
        width,
        height,
        data_window: dw,
        display_window: header["displayWindow"].clone(),
        compression: compression.clone(),
        line_order: header["lineOrder"].clone(),
        tiles: None,
        header: header.clone(),
        types: types.clone(),
        channels,
        missing: 0,
        chunk_count: 0.0,
        lines_per_chunk: 0,
        tiles_x: 0,
        tiles_y: 0,
        table_length: 0.0,
    };
    if tiled {
        let t = header.get("tiles");
        let req = || damaged(msg("ccexr.damaged.required", &[("name", "tiles".to_string())]));
        let Some(t) = t else { return Err(req()) };
        let (xs, ys) = (t["xSize"].as_f64().unwrap_or(0.0), t["ySize"].as_f64().unwrap_or(0.0));
        if !ty_is("tiles", "tiledesc")
            || xs < 1.0
            || ys < 1.0
            || xs > 16777216.0
            || ys > 16777216.0
            || t["levelMode"].as_str() == Some("unknown")
        {
            return Err(req());
        }
        part.tiles = Some(t.clone());
        let up = t["roundingMode"].as_str() == Some("up");
        let lg = |x: f64| if up { ceil_log2(x) } else { floor_log2(x) };
        let tiles_in = |sz: f64, tsz: f64| (sz / tsz).ceil();
        let (w, hh) = (width as f64, height as f64);
        let mut count = 0.0;
        match t["levelMode"].as_str() {
            Some("one") => count = tiles_in(w, xs) * tiles_in(hh, ys),
            Some("mipmap") => {
                let n = lg(js::max(w, hh)) + 1;
                for l in 0..n {
                    count += tiles_in(level_size(w, l, up), xs) * tiles_in(level_size(hh, l, up), ys);
                }
            }
            _ => {
                let (nx, ny) = (lg(w) + 1, lg(hh) + 1);
                for ly in 0..ny {
                    for lx in 0..nx {
                        count += tiles_in(level_size(w, lx, up), xs) * tiles_in(level_size(hh, ly, up), ys);
                    }
                }
            }
        }
        part.chunk_count = count;
        part.tiles_x = tiles_in(w, xs) as i64;
        part.tiles_y = tiles_in(hh, ys) as i64;
    } else {
        part.lines_per_chunk = lines_of(&compression).unwrap_or(1);
        part.chunk_count = (height as f64 / part.lines_per_chunk as f64).ceil();
    }
    part.table_length = match header.get("chunkCount").and_then(Value::as_f64) {
        Some(n) if n >= 0.0 && types.get("chunkCount").map(String::as_str) == Some("int") => n,
        _ => part.chunk_count,
    };
    Ok(part)
}

// ---------------------------------------------------------------- blocks

struct Row {
    ci: usize,
    y: i64,
    n: i64,
    at: usize,
}
struct Layout {
    rows: Vec<Row>,
    bytes: usize,
}

fn block_rows(part: &Part, y0: i64, y1: i64, x0: i64, x1: i64) -> Layout {
    let mut rows = Vec::new();
    let mut bytes = 0usize;
    for y in y0..=y1 {
        for (ci, c) in part.channels.iter().enumerate() {
            if modp(y, c.y_sampling) != 0 {
                continue;
            }
            let n = samples_in(x0, x1, c.x_sampling);
            if n == 0 {
                continue;
            }
            rows.push(Row { ci, y, n, at: bytes });
            bytes += n as usize * c.ty.size();
        }
    }
    Layout { rows, bytes }
}

fn undo_predictor(mut t: Vec<u8>) -> Vec<u8> {
    let n = t.len();
    for i in 1..n {
        t[i] = (t[i - 1] as u32 + t[i] as u32).wrapping_sub(128) as u8;
    }
    let mut out = vec![0u8; n];
    let half = n.div_ceil(2);
    let (mut i, mut j) = (0, 0);
    while i < n {
        out[i] = t[j];
        i += 1;
        if i < n {
            out[i] = t.get(half + j).copied().unwrap_or(0);
            i += 1;
        }
        j += 1;
    }
    out
}

fn rle_decode(src: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; size];
    let (mut i, mut o) = (0usize, 0usize);
    while i < src.len() {
        let c = src[i] as i8 as i32;
        i += 1;
        if c < 0 {
            let n = (-c) as usize;
            if i + n > src.len() || o + n > size {
                return Err("RLE run past the end".into());
            }
            out[o..o + n].copy_from_slice(&src[i..i + n]);
            i += n;
            o += n;
        } else {
            let n = c as usize + 1;
            if i >= src.len() || o + n > size {
                return Err("RLE run past the end".into());
            }
            let v = src[i];
            i += 1;
            for s in &mut out[o..o + n] {
                *s = v;
            }
            o += n;
        }
    }
    if o != size {
        return Err("RLE unpacks to the wrong size".into());
    }
    Ok(out)
}

struct Plane {
    ci: usize,
    rows: Vec<usize>,
    nx: usize,
    ny: usize,
    w: usize,
    data: Vec<u16>,
}
fn planes_of(part: &Part, layout: &Layout) -> Vec<Plane> {
    let mut planes: Vec<Plane> = part
        .channels
        .iter()
        .enumerate()
        .map(|(ci, c)| Plane { ci, rows: Vec::new(), nx: 0, ny: 0, w: c.ty.size() / 2, data: Vec::new() })
        .collect();
    for (ri, row) in layout.rows.iter().enumerate() {
        if let Some(p) = planes.get_mut(row.ci) {
            p.rows.push(ri);
            p.nx = row.n as usize;
        }
    }
    for p in &mut planes {
        p.ny = p.rows.len();
        p.data = vec![0u16; p.nx * p.ny * p.w];
    }
    planes
}

fn byte(raw: &[u8], i: usize) -> u32 {
    raw.get(i).copied().unwrap_or(0) as u32
}

fn pxr24_decode(part: &Part, layout: &Layout, src: &[u8]) -> Result<Vec<u8>, String> {
    let ty_of = |row: &Row| part.channels.get(row.ci).map_or(PixType::Uint, |c| c.ty);
    let mut size = 0usize;
    for row in &layout.rows {
        let t = ty_of(row);
        size += row.n as usize * if t == PixType::Float { 3 } else { t.size() };
    }
    let raw = inflate_zlib(src, size)?;
    let mut out = vec![0u8; layout.bytes];
    let mut at = 0usize;
    for row in &layout.rows {
        let t = ty_of(row);
        let w = row.n as usize;
        let mut pixel: u32 = 0;
        for x in 0..w {
            match t {
                PixType::Uint => {
                    let v = (byte(&raw, at + x) << 24)
                        | (byte(&raw, at + w + x) << 16)
                        | (byte(&raw, at + 2 * w + x) << 8)
                        | byte(&raw, at + 3 * w + x);
                    pixel = pixel.wrapping_add(v);
                    out[row.at + x * 4..row.at + x * 4 + 4].copy_from_slice(&pixel.to_le_bytes());
                }
                PixType::Half => {
                    let v = (byte(&raw, at + x) << 8) | byte(&raw, at + w + x);
                    pixel = pixel.wrapping_add(v);
                    out[row.at + x * 2..row.at + x * 2 + 2].copy_from_slice(&((pixel & 0xffff) as u16).to_le_bytes());
                }
                PixType::Float => {
                    let v = (byte(&raw, at + x) << 24) | (byte(&raw, at + w + x) << 16) | (byte(&raw, at + 2 * w + x) << 8);
                    pixel = pixel.wrapping_add(v);
                    out[row.at + x * 4..row.at + x * 4 + 4].copy_from_slice(&pixel.to_le_bytes());
                }
            }
        }
        at += w * if t == PixType::Float { 3 } else { t.size() };
    }
    Ok(out)
}

fn b44_log_table() -> &'static [u16] {
    static T: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let h = half_table();
        (0..65536usize)
            .map(|x| {
                if (x & 0x7c00) == 0x7c00 || x > 0x8000 {
                    0
                } else {
                    let l = (libm::log(h[x] as f64) as f32) as f64;
                    float_to_half(((8.0 * l) as f32) as f64)
                }
            })
            .collect()
    })
}

fn b44_unpack14(b: &[u8], i: usize, s: &mut [u16; 16]) {
    let at = |j: usize| b.get(i + j).copied().unwrap_or(0) as i64;
    s[0] = ((at(0) << 8) | at(1)) as u16;
    let shift = (at(2) >> 2) as u32;
    let bias = 0x20i32.wrapping_shl(shift) as i64;
    let mul = 1i32.wrapping_shl(shift) as i64;
    let d = |k: i64| (k & 0x3f) * mul - bias;
    let ad = |a: u16, k: i64| ((a as i64 + d(k)).rem_euclid(65536)) as u16;
    s[4] = ad(s[0], (at(2) << 4) | (at(3) >> 4));
    s[8] = ad(s[4], (at(3) << 2) | (at(4) >> 6));
    s[12] = ad(s[8], at(4));
    s[1] = ad(s[0], at(5) >> 2);
    s[5] = ad(s[4], (at(5) << 4) | (at(6) >> 4));
    s[9] = ad(s[8], (at(6) << 2) | (at(7) >> 6));
    s[13] = ad(s[12], at(7));
    s[2] = ad(s[1], at(8) >> 2);
    s[6] = ad(s[5], (at(8) << 4) | (at(9) >> 4));
    s[10] = ad(s[9], (at(9) << 2) | (at(10) >> 6));
    s[14] = ad(s[13], at(10));
    s[3] = ad(s[2], at(11) >> 2);
    s[7] = ad(s[6], (at(11) << 4) | (at(12) >> 4));
    s[11] = ad(s[10], (at(12) << 2) | (at(13) >> 6));
    s[15] = ad(s[14], at(13));
    for v in s.iter_mut() {
        *v = if *v & 0x8000 != 0 { *v & 0x7fff } else { !*v };
    }
}

fn b44_decode(part: &Part, layout: &Layout, src: &[u8]) -> Result<Vec<Plane>, String> {
    let mut planes = planes_of(part, layout);
    let mut s = [0u16; 16];
    let mut i = 0usize;
    for p in &mut planes {
        let (nx, ny) = (p.nx, p.ny);
        if nx == 0 || ny == 0 {
            continue;
        }
        let Some(c) = part.channels.get(p.ci) else { continue };
        if c.ty != PixType::Half {
            let n = nx * ny * 4;
            if i + n > src.len() {
                return Err("B44 data cut short".into());
            }
            for k in 0..nx * ny * 2 {
                p.data[k] = u16::from_le_bytes([src[i + k * 2], src[i + k * 2 + 1]]);
            }
            i += n;
            continue;
        }
        for y in (0..ny).step_by(4) {
            for x in (0..nx).step_by(4) {
                if i + 3 > src.len() {
                    return Err("B44 data cut short".into());
                }
                if src[i + 2] >= (13 << 2) {
                    let mut v = ((src[i] as u16) << 8) | src[i + 1] as u16;
                    v = if v & 0x8000 != 0 { v & 0x7fff } else { !v };
                    s = [v; 16];
                    i += 3;
                } else {
                    if i + 14 > src.len() {
                        return Err("B44 data cut short".into());
                    }
                    b44_unpack14(src, i, &mut s);
                    i += 14;
                }
                if c.p_linear != 0 {
                    let t = b44_log_table();
                    for v in s.iter_mut() {
                        *v = t[*v as usize];
                    }
                }
                for r in 0..4 {
                    if y + r >= ny {
                        break;
                    }
                    for q in 0..4 {
                        if x + q >= nx {
                            break;
                        }
                        p.data[(y + r) * nx + x + q] = s[r * 4 + q];
                    }
                }
            }
        }
    }
    Ok(planes)
}

fn planes_to_packed(layout: &Layout, planes: &[Plane], size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size];
    for p in planes {
        for (r, &ri) in p.rows.iter().enumerate() {
            let Some(row) = layout.rows.get(ri) else { continue };
            let words = p.nx * p.w;
            for k in 0..words {
                let at = row.at + k * 2;
                if let (Some(slot), Some(v)) = (out.get_mut(at..at + 2), p.data.get(r * words + k)) {
                    slot.copy_from_slice(&v.to_le_bytes());
                }
            }
        }
    }
    out
}

fn unpack_block(part: &Part, layout: &Layout, src: &[u8]) -> Result<Vec<u8>, String> {
    let size = layout.bytes;
    if src.len() == size {
        return Ok(src.to_vec());
    }
    match part.compression.as_str() {
        "none" => Err("wrong size".into()),
        "rle" => Ok(undo_predictor(rle_decode(src, size)?)),
        "zips" | "zip" => Ok(undo_predictor(inflate_zlib(src, size)?)),
        "pxr24" => pxr24_decode(part, layout, src),
        "piz" => {
            let mut planes = planes_of(part, layout);
            {
                let mut ps: Vec<PizPlaneMut> =
                    planes.iter_mut().map(|p| PizPlaneMut { nx: p.nx, ny: p.ny, w: p.w, data: &mut p.data }).collect();
                piz_decode(src, &mut ps)?;
            }
            Ok(planes_to_packed(layout, &planes, size))
        }
        "b44" | "b44a" => {
            let planes = b44_decode(part, layout, src)?;
            Ok(planes_to_packed(layout, &planes, size))
        }
        _ => Err("not read".into()),
    }
}

fn store_block(part: &mut Part, layout: &Layout, bytes: &[u8], x_off: i64) {
    let h = half_table();
    for row in &layout.rows {
        let Some(c) = part.channels.get_mut(row.ci) else { continue };
        let sy = (row.y - c.y0) as f64 / c.y_sampling as f64;
        let base = sy * c.width as f64 + x_off as f64;
        let mut at = row.at;
        let ty = c.ty;
        let Some(d) = c.data.as_mut() else { continue };
        for i in 0..row.n {
            let idx = base + i as f64;
            let ok = idx >= 0.0 && idx.fract() == 0.0;
            let w = ty.size();
            let b = bytes.get(at..at + w);
            at += w;
            let (Some(b), true) = (b, ok) else { continue };
            let idx = idx as usize;
            match (&mut *d, ty) {
                (Samples::F32(v), PixType::Half) => {
                    if let Some(s) = v.get_mut(idx) {
                        *s = h[u16::from_le_bytes([b[0], b[1]]) as usize];
                    }
                }
                (Samples::F32(v), _) => {
                    if let Some(s) = v.get_mut(idx) {
                        *s = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    }
                }
                (Samples::U32(v), _) => {
                    if let Some(s) = v.get_mut(idx) {
                        *s = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- reading

fn read_i32(b: &[u8], at: usize) -> Result<i32, String> {
    match b.get(at..at + 4) {
        Some(s) => Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]])),
        None => Err("cut short".into()),
    }
}

struct Key {
    key: String,
    at: usize,
    next: usize,
}
fn chunk_key_at(b: &[u8], off: usize, p: Option<&Part>, multipart: bool, pi: usize) -> Option<Key> {
    let mut at = off;
    if multipart {
        if read_i32(b, at).ok()? as i64 != pi as i64 {
            return None;
        }
        at += 4;
    }
    let p = p?;
    if p.tiles.is_some() {
        let tx = read_i32(b, at).ok()?;
        let ty = read_i32(b, at + 4).ok()?;
        let lx = read_i32(b, at + 8).ok()?;
        let ly = read_i32(b, at + 12).ok()?;
        let size = read_i32(b, at + 16).ok()?;
        if tx < 0 || ty < 0 || lx < 0 || ly < 0 || size < 0 || at + 20 + size as usize > b.len() {
            return None;
        }
        return Some(Key { key: format!("{tx},{ty},{lx},{ly}"), at, next: at + 20 + size as usize });
    }
    let y = read_i32(b, at).ok()? as i64;
    let size = read_i32(b, at + 4).ok()?;
    let dw = p.data_window;
    if y < dw.y_min || y > dw.y_max || (y - dw.y_min) % p.lines_per_chunk != 0 || size < 0 || at + 8 + size as usize > b.len() {
        return None;
    }
    Some(Key { key: y.to_string(), at, next: at + 8 + size as usize })
}

/// What a part of a multi-part file that could not be set up is listed as.
#[derive(Clone, Debug)]
pub struct PartError {
    pub index: usize,
    pub name: Value,
    pub error: String,
    pub code: String,
}

/// One entry of [`ExrImage::parts`].
#[derive(Clone, Debug)]
pub enum PartOut {
    Ok(Box<Part>),
    Err(PartError),
}

#[derive(Clone, Debug, Default)]
pub struct ReadOpts {
    pub part: Option<usize>,
    pub all_parts: Option<bool>,
    pub strict: bool,
    pub limits: Option<Limits>,
}

#[derive(Clone, Debug)]
pub struct ExrImage {
    pub version: u32,
    pub multipart: bool,
    /// The part spread on top (`opts.part`, else the first readable).
    pub main: Part,
    pub parts: Vec<PartOut>,
    pub notes: Vec<String>,
    pub incomplete: bool,
}

enum Slot {
    Ok(Box<Part>),
    Err { index: usize, name: Value, error: ExrError, chunk_count: Option<f64> },
}

fn alloc(c: &mut Channel) {
    let n = (c.width * c.height).max(0) as usize;
    c.data = Some(if c.ty == PixType::Uint { Samples::U32(vec![0; n]) } else { Samples::F32(vec![0.0; n]) });
}

/// `readExr(bytes, opts)`.
pub fn read_exr(bytes: &[u8], opts: &ReadOpts) -> Res<ExrImage> {
    let limits = opts.limits.unwrap_or_default();
    if !is_exr(bytes) {
        return Err(ExrError { code: "not_exr".into(), message: msg("ccexr.not_exr", &[]) });
    }
    let mut r = Reader { b: bytes, pos: 4, end: bytes.len() };
    let ver = r.u32(&msg("ccexr.damaged.header_end", &[]))?;
    let version = ver & 0xff;
    if version != 2 && version != 1 {
        return Err(unsupported(msg("ccexr.unsupported.version", &[("version", version.to_string())])));
    }
    let long_names = ver & 0x400 != 0;
    let multipart = ver & 0x1000 != 0;
    if ver & 0x800 != 0 && !multipart {
        return Err(unsupported(msg("ccexr.unsupported.deep", &[])));
    }
    let mut notes: Vec<String> = Vec::new();
    let mut headers: Vec<Header> = Vec::new();
    if multipart {
        loop {
            if r.pos >= r.end {
                return Err(damaged(msg("ccexr.damaged.parts", &[])));
            }
            if bytes.get(r.pos).copied() == Some(0) {
                r.pos += 1;
                break;
            }
            let h = read_header(&mut r, long_names, &limits)?;
            if !h.header.contains_key("name") || !h.header.contains_key("type") {
                return Err(damaged(msg("ccexr.damaged.parts", &[])));
            }
            headers.push(h);
            if headers.len() > limits.parts {
                return Err(damaged(msg("ccexr.damaged.parts", &[])));
            }
        }
        if headers.is_empty() {
            return Err(damaged(msg("ccexr.damaged.parts", &[])));
        }
    } else {
        headers.push(read_header(&mut r, long_names, &limits)?);
    }
    let mut set: Vec<Slot> = Vec::new();
    for (i, h) in headers.iter().enumerate() {
        match setup_part(h, if multipart { 0 } else { ver }, &limits, i) {
            Ok(p) => set.push(Slot::Ok(Box::new(p))),
            Err(e) => {
                if !multipart {
                    return Err(e);
                }
                let cc = h.header.get("chunkCount").and_then(Value::as_f64);
                set.push(Slot::Err { index: i, name: h.header.get("name").cloned().unwrap_or(Value::Null), error: e, chunk_count: cc });
            }
        }
    }
    let mut tables: Vec<Vec<f64>> = Vec::new();
    for p in &set {
        let n = match p {
            Slot::Err { chunk_count, .. } => *chunk_count,
            Slot::Ok(p) => Some(p.table_length),
        };
        let Some(n) = n else { return Err(damaged(msg("ccexr.damaged.parts", &[]))) };
        if n < 0.0 || n * 8.0 > r.left() as f64 {
            return Err(damaged(msg("ccexr.damaged.offsets", &[])));
        }
        let mut t = Vec::new();
        for _ in 0..n as usize {
            t.push(r.u64(&msg("ccexr.damaged.offsets", &[]))?);
        }
        tables.push(t);
    }
    let chunks_start = r.pos;
    let pick = opts.part.unwrap_or(0);
    let want = |i: usize| opts.all_parts != Some(false) || i == pick;
    let mut located: Vec<HashMap<String, usize>> = set.iter().map(|_| HashMap::new()).collect();
    let mut bad = false;
    for (i, s) in set.iter().enumerate() {
        let p = if let Slot::Ok(p) = s { Some(&**p) } else { None };
        for &off in &tables[i] {
            if !(off >= chunks_start as f64 && off < bytes.len() as f64) {
                bad = true;
                continue;
            }
            match chunk_key_at(bytes, off as usize, p, multipart, i) {
                None => bad = true,
                Some(k) => {
                    located[i].insert(k.key, k.at);
                }
            }
        }
    }
    if bad {
        let mut pos = chunks_start;
        let mut found = 0;
        while pos + 8 <= bytes.len() {
            let pi = if multipart { read_i32(bytes, pos).unwrap_or(-1) } else { 0 };
            let Some(Slot::Ok(p)) = usize::try_from(pi).ok().and_then(|i| set.get(i)) else { break };
            let pi = pi as usize;
            let Some(k) = chunk_key_at(bytes, pos, Some(p), multipart, pi) else { break };
            if !located[pi].contains_key(&k.key) {
                located[pi].insert(k.key.clone(), k.at);
                found += 1;
            }
            pos = k.next;
        }
        if found > 0 {
            notes.push(msg("ccexr.note.rebuilt_offsets", &[]));
        }
    }
    let mut out: Vec<PartOut> = Vec::new();
    for (i, s) in set.into_iter().enumerate() {
        let mut p = match s {
            Slot::Err { index, name, error, .. } => {
                out.push(PartOut::Err(PartError { index, name, error: error.message, code: error.code }));
                continue;
            }
            Slot::Ok(p) => p,
        };
        if !want(i) {
            out.push(PartOut::Ok(p));
            continue;
        }
        for c in &mut p.channels {
            alloc(c);
        }
        let dw = p.data_window;
        let mut missing = 0i64;
        let loc = &located[i];
        if let Some(t) = p.tiles.clone() {
            let lm = t["levelMode"].as_str().unwrap_or("");
            if lm != "one" {
                notes.push(msg("ccexr.note.levels", &[("kind", lm.to_string())]));
            }
            let (xsz, ysz) = (t["xSize"].as_i64().unwrap_or(1), t["ySize"].as_i64().unwrap_or(1));
            for ty in 0..p.tiles_y {
                for tx in 0..p.tiles_x {
                    let at = loc.get(&format!("{tx},{ty},0,0")).copied();
                    let x0 = dw.x_min + tx * xsz;
                    let y0 = dw.y_min + ty * ysz;
                    let x1 = dw.x_max.min(x0 + xsz - 1);
                    let y1 = dw.y_max.min(y0 + ysz - 1);
                    let Some(at) = at else {
                        missing += 1;
                        continue;
                    };
                    let res = (|| -> Result<(), String> {
                        let size = read_i32(bytes, at + 16)?;
                        let layout = block_rows(&p, y0, y1, x0, x1);
                        if layout.bytes as f64 > limits.chunk_bytes {
                            return Err("block too large".into());
                        }
                        let a = (at + 20).min(bytes.len());
                        let e = (at as i64 + 20 + size as i64).clamp(a as i64, bytes.len() as i64) as usize;
                        let data = unpack_block(&p, &layout, &bytes[a..e])?;
                        store_block(&mut p, &layout, &data, x0 - dw.x_min);
                        Ok(())
                    })();
                    if let Err(why) = res {
                        missing += 1;
                        if opts.strict {
                            return Err(damaged(msg("ccexr.damaged.chunk", &[("why", why)])));
                        }
                    }
                }
            }
        } else {
            let mut ci = 0.0;
            while ci < p.chunk_count {
                let y0 = dw.y_min + ci as i64 * p.lines_per_chunk;
                let y1 = dw.y_max.min(y0 + p.lines_per_chunk - 1);
                ci += 1.0;
                let Some(at) = loc.get(&y0.to_string()).copied() else {
                    missing += 1;
                    continue;
                };
                let res = (|| -> Result<(), String> {
                    let size = read_i32(bytes, at + 4)?;
                    let layout = block_rows(&p, y0, y1, dw.x_min, dw.x_max);
                    if layout.bytes as f64 > limits.chunk_bytes {
                        return Err("block too large".into());
                    }
                    let a = (at + 8).min(bytes.len());
                    let e = (at as i64 + 8 + size as i64).clamp(a as i64, bytes.len() as i64) as usize;
                    let data = unpack_block(&p, &layout, &bytes[a..e])?;
                    store_block(&mut p, &layout, &data, 0);
                    Ok(())
                })();
                if let Err(why) = res {
                    missing += 1;
                    if opts.strict {
                        return Err(damaged(msg("ccexr.damaged.chunk", &[("why", why)])));
                    }
                }
            }
        }
        p.missing = missing;
        if missing > 0 {
            notes.push(msg("ccexr.note.missing_chunks", &[("n", missing.to_string())]));
        }
        out.push(PartOut::Ok(p));
    }
    let main = match out.get(pick) {
        Some(PartOut::Ok(p)) => Some((**p).clone()),
        _ => out.iter().find_map(|p| if let PartOut::Ok(p) = p { Some((**p).clone()) } else { None }),
    };
    let Some(main) = main else {
        return Err(match out.first() {
            Some(PartOut::Err(e)) => {
                ExrError { code: if e.code.is_empty() { "unsupported".into() } else { e.code.clone() }, message: e.error.clone() }
            }
            _ => ExrError { code: "unsupported".into(), message: String::new() },
        });
    };
    let incomplete = out.iter().any(|p| matches!(p, PartOut::Ok(p) if p.missing > 0));
    Ok(ExrImage { version, multipart, main, parts: out, notes, incomplete })
}

// ---------------------------------------------------------------- layers and RGBA

/// One layer of a part: its name ("" = the main layer) and its channels by short name.
#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub channels: Vec<(String, usize)>,
}

/// `layersOf(part)`: channels grouped by the prefix before their last dot; `channels` holds indexes into `part.channels`.
pub fn layers_of(part: &Part) -> Vec<Layer> {
    let mut out: Vec<Layer> = Vec::new();
    for (i, c) in part.channels.iter().enumerate() {
        let (layer, key) = match c.name.rfind('.') {
            Some(d) => (c.name[..d].to_string(), c.name[d + 1..].to_string()),
            None => (String::new(), c.name.clone()),
        };
        let at = match out.iter().position(|l| l.name == layer) {
            Some(a) => a,
            None => {
                out.push(Layer { name: layer, channels: Vec::new() });
                out.len() - 1
            }
        };
        let l = &mut out[at];
        match l.channels.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = i,
            None => l.channels.push((key, i)),
        }
    }
    out
}

/// `rgbaOf` result: width, height, RGBA f32 data and the layer used.
#[derive(Clone, Debug)]
pub struct Rgba {
    pub width: i64,
    pub height: i64,
    pub data: Vec<f32>,
    pub layer: String,
}

/// `rgbaOf(part, { layer })`; `None` when there is no such layer. A part whose pixels were not read has no data to give: an error.
pub fn rgba_of(part: &Part, layer: Option<&str>) -> Res<Option<Rgba>> {
    let layers = layers_of(part);
    let has = |l: &Layer, k: &str| l.channels.iter().any(|(n, _)| n == k);
    let l = match layer {
        Some(n) => layers.iter().find(|l| l.name == n),
        None => layers
            .iter()
            .find(|l| l.name.is_empty() && (has(l, "R") || has(l, "Y")))
            .or_else(|| layers.iter().find(|l| has(l, "R") || has(l, "Y")))
            .or(layers.first()),
    };
    let Some(l) = l else { return Ok(None) };
    let (width, height) = (part.width, part.height);
    let pick = |keys: &[&str]| -> Option<&Channel> {
        for k in keys {
            if let Some((_, i)) = l.channels.iter().find(|(n, _)| n == k) {
                return part.channels.get(*i);
            }
        }
        None
    };
    let no_data = || ExrError { code: "type_error".into(), message: "channel has no data".into() };
    let get = |c: &Channel, i: i64| -> Res<f32> {
        let d = c.data.as_ref().ok_or_else(no_data)?;
        let idx = if c.width == width && c.height == height {
            i
        } else {
            let x = i % width;
            let y = i / width;
            (c.height - 1).min(((y as f64) / c.y_sampling as f64).floor() as i64) * c.width
                + (c.width - 1).min(((x as f64) / c.x_sampling as f64).floor() as i64)
        };
        let idx = usize::try_from(idx).unwrap_or(usize::MAX);
        Ok(match d {
            Samples::F32(v) => v.get(idx).copied().unwrap_or(f32::NAN),
            Samples::U32(v) => v.get(idx).map_or(f32::NAN, |x| *x as f32),
        })
    };
    let rc = pick(&["R", "r", "Y"]);
    let gc = pick(&["G", "g", "Y"]).or(rc);
    let bc = pick(&["B", "b", "Y"]).or(rc);
    let ac = pick(&["A", "a"]);
    let n = (width * height).max(0);
    let mut data = vec![0f32; n as usize * 4];
    for i in 0..n {
        let o = i as usize * 4;
        data[o] = if let Some(c) = rc { get(c, i)? } else { 0.0 };
        data[o + 1] = if let Some(c) = gc { get(c, i)? } else { 0.0 };
        data[o + 2] = if let Some(c) = bc { get(c, i)? } else { 0.0 };
        data[o + 3] = if let Some(c) = ac { get(c, i)? } else { 1.0 };
    }
    Ok(Some(Rgba { width, height, data, layer: l.name.clone() }))
}

// ---------------------------------------------------------------- Radiance .hdr (exr/hdr.js reader, exr/index.js readHdrImage)

/// `isHdr(bytes)`.
pub fn is_hdr(b: &[u8]) -> bool {
    b.len() > 2 && b[0] == 0x23 && b[1] == 0x3f
}

fn hdr_dmg(key: &str) -> ExrError {
    ExrError { code: "damaged".into(), message: msg("ccexr.hdr.damaged", &[("reason", msg(key, &[]))]) }
}

/// `readHdr` result: RGB f32 samples, top row first.
#[derive(Clone, Debug)]
pub struct HdrImage {
    pub width: i64,
    pub height: i64,
    pub data: Vec<f32>,
    pub exposure: f64,
    pub xyz: bool,
    pub header: Vec<(String, String)>,
}

fn read_row(b: &[u8], mut pos: usize, scan: &mut [u8], len: usize) -> Res<usize> {
    let at = |i: usize| b.get(i).copied().unwrap_or(0);
    if pos + 4 > b.len() {
        return Err(hdr_dmg("ccexr.hdr.short"));
    }
    if (8..0x8000).contains(&len) && at(pos) == 2 && at(pos + 1) == 2 && at(pos + 2) & 0x80 == 0 {
        if (((at(pos + 2) as usize) << 8) | at(pos + 3) as usize) != len {
            return Err(hdr_dmg("ccexr.hdr.run"));
        }
        pos += 4;
        for k in 0..4 {
            let mut i = 0;
            while i < len {
                if pos >= b.len() {
                    return Err(hdr_dmg("ccexr.hdr.short"));
                }
                let mut n = at(pos) as usize;
                pos += 1;
                if n > 128 {
                    n -= 128;
                    if i + n > len || pos >= b.len() {
                        return Err(hdr_dmg("ccexr.hdr.run"));
                    }
                    let v = at(pos);
                    pos += 1;
                    for _ in 0..n {
                        scan[i * 4 + k] = v;
                        i += 1;
                    }
                } else {
                    if n == 0 || i + n > len || pos + n > b.len() {
                        return Err(hdr_dmg("ccexr.hdr.run"));
                    }
                    for _ in 0..n {
                        scan[i * 4 + k] = at(pos);
                        pos += 1;
                        i += 1;
                    }
                }
            }
        }
        return Ok(pos);
    }
    let mut i = 0usize;
    let mut shift = 0u32;
    while i < len {
        if pos + 4 > b.len() {
            return Err(hdr_dmg("ccexr.hdr.short"));
        }
        if at(pos) == 1 && at(pos + 1) == 1 && at(pos + 2) == 1 {
            if i == 0 {
                return Err(hdr_dmg("ccexr.hdr.run"));
            }
            let n = at(pos + 3) as f64 * 2f64.powi(shift as i32);
            if i as f64 + n > len as f64 {
                return Err(hdr_dmg("ccexr.hdr.run"));
            }
            for _ in 0..n as usize {
                scan.copy_within((i - 1) * 4..i * 4, i * 4);
                i += 1;
            }
            shift += 8;
        } else {
            scan[i * 4..i * 4 + 4].copy_from_slice(&[at(pos), at(pos + 1), at(pos + 2), at(pos + 3)]);
            i += 1;
            shift = 0;
        }
        pos += 4;
    }
    Ok(pos)
}

/// `readHdr(bytes, { limits })`.
pub fn read_hdr(b: &[u8], limits: Option<Limits>) -> Res<HdrImage> {
    let limits = limits.unwrap_or_default();
    if !is_hdr(b) {
        return Err(ExrError { code: "not_exr".into(), message: msg("ccexr.hdr.not_hdr", &[]) });
    }
    let mut pos = 0usize;
    let mut line = |pos: &mut usize| -> Option<String> {
        let start = *pos;
        while *pos < b.len() && b[*pos] != 0x0a {
            *pos += 1;
        }
        if *pos >= b.len() || *pos - start > 4096 {
            return None;
        }
        let s: String = b[start..*pos].iter().map(|&c| c as char).collect();
        *pos += 1;
        Some(s.strip_suffix('\r').map_or(s.clone(), str::to_string))
    };
    let mut header: Vec<(String, String)> = Vec::new();
    let mut exposure = 1.0f64;
    let mut format: Option<String> = None;
    let mut first = true;
    let mut n = 0;
    loop {
        let s = line(&mut pos);
        let Some(s) = s.filter(|_| n <= 1000) else { return Err(hdr_dmg("ccexr.hdr.size")) };
        n += 1;
        if first {
            first = false;
            continue;
        }
        if s.is_empty() {
            break;
        }
        if s.starts_with('#') {
            continue;
        }
        if let Some(eq) = s.find('=').filter(|e| *e > 0) {
            let k = js::trim(&s[..eq]).to_string();
            let v = js::trim(&s[eq + 1..]).to_string();
            if k == "FORMAT" {
                format = Some(v.clone());
            } else if k == "EXPOSURE" {
                let e = js::str_num(&v);
                if e > 0.0 && e.is_finite() {
                    exposure *= e;
                }
            }
            match header.iter_mut().find(|(hk, _)| *hk == k) {
                Some(slot) => slot.1 = format!("{}\n{}", slot.1, v),
                None => header.push((k, v)),
            }
        }
    }
    if let Some(f) = &format {
        if f != "32-bit_rle_rgbe" && f != "32-bit_rle_xyze" {
            return Err(ExrError {
                code: "damaged".into(),
                message: msg("ccexr.hdr.damaged", &[("reason", msg("ccexr.hdr.format", &[("format", f.clone())]))]),
            });
        }
    }
    let res = line(&mut pos);
    let toks: Vec<&str> = res.as_deref().map(|r| js::trim(r).split(js::is_ws).filter(|t| !t.is_empty()).collect()).unwrap_or_default();
    let sign_axis = |t: &str| -> Option<(char, char)> {
        let c: Vec<char> = t.chars().collect();
        (c.len() == 2 && (c[0] == '-' || c[0] == '+') && (c[1] == 'X' || c[1] == 'Y')).then(|| (c[0], c[1]))
    };
    let digits = |t: &str| -> Option<f64> { (!t.is_empty() && t.bytes().all(|c| c.is_ascii_digit())).then(|| js::str_num(t)) };
    let parsed =
        if toks.len() == 4 { (sign_axis(toks[0]), digits(toks[1]), sign_axis(toks[2]), digits(toks[3])) } else { (None, None, None, None) };
    let (Some((s1, a1)), Some(n1), Some((s2, a2)), Some(n2)) = parsed else { return Err(hdr_dmg("ccexr.hdr.size")) };
    if a1 == a2 {
        return Err(hdr_dmg("ccexr.hdr.size"));
    }
    let y_major = a1 == 'Y';
    let width = if y_major { n2 } else { n1 };
    let height = if y_major { n1 } else { n2 };
    if !(width >= 1.0 && height >= 1.0) {
        return Err(hdr_dmg("ccexr.hdr.size"));
    }
    if width * height > limits.pixels {
        return Err(ExrError {
            code: "too_big".into(),
            message: msg("ccexr.hdr.too_big", &[("n", n_str(js::round(width * height / 1e6)))]),
        });
    }
    let (rows, len) = (n1 as usize, n2 as usize);
    let (sy, sx) = if y_major { (s1, s2) } else { (s2, s1) };
    let (w, h) = (width as usize, height as usize);
    let mut data = vec![0f32; w * h * 3];
    let mut scan = vec![0u8; len * 4];
    let exp: Vec<f64> = (0..256).map(|e| if e == 0 { 0.0 } else { 2f64.powi(e - 136) }).collect();
    for r in 0..rows {
        pos = read_row(b, pos, &mut scan, len)?;
        for c in 0..len {
            let (x, y) = if y_major {
                (if sx == '+' { c } else { w - 1 - c }, if sy == '-' { r } else { h - 1 - r })
            } else {
                (if sx == '+' { r } else { w - 1 - r }, if sy == '-' { c } else { h - 1 - c })
            };
            let o = (y * w + x) * 3;
            let e = scan[c * 4 + 3] as usize;
            if e == 0 {
                continue;
            }
            let f = exp[e];
            for k in 0..3 {
                data[o + k] = ((scan[c * 4 + k] as f64 + 0.5) * f) as f32;
            }
        }
    }
    Ok(HdrImage { width: w as i64, height: h as i64, data, exposure, xyz: format.as_deref() == Some("32-bit_rle_xyze"), header })
}

/// `readHdrImage` result.
#[derive(Clone, Debug)]
pub struct HdrRgba {
    pub width: i64,
    pub height: i64,
    pub data: Vec<f32>,
    pub format: &'static str,
    pub exposure: Option<f64>,
    pub notes: Vec<String>,
    pub incomplete: bool,
}

/// `readHdrImage(bytes, opts)`: EXR or Radiance by the first bytes, as linear RGBA, top row first.
pub fn read_hdr_image(bytes: &[u8], opts: &ReadOpts, layer: Option<&str>) -> Res<HdrRgba> {
    if is_exr(bytes) {
        let e = read_exr(bytes, opts)?;
        let img = rgba_of(&e.main, layer)?;
        let Some(img) = img else {
            return Err(ExrError { code: "type_error".into(), message: "no layer".into() });
        };
        return Ok(HdrRgba {
            width: img.width,
            height: img.height,
            data: img.data,
            format: "exr",
            exposure: None,
            notes: e.notes,
            incomplete: e.incomplete,
        });
    }
    if is_hdr(bytes) {
        let h = read_hdr(bytes, opts.limits)?;
        let n = (h.width * h.height) as usize;
        let mut data = vec![0f32; n * 4];
        for i in 0..n {
            data[i * 4..i * 4 + 3].copy_from_slice(&h.data[i * 3..i * 3 + 3]);
            data[i * 4 + 3] = 1.0;
        }
        return Ok(HdrRgba {
            width: h.width,
            height: h.height,
            data,
            format: "hdr",
            exposure: Some(h.exposure),
            notes: Vec::new(),
            incomplete: false,
        });
    }
    Err(ExrError { code: "not_exr".into(), message: msg("ccexr.not_exr", &[]) })
}
