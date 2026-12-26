//! io/gltf-read.js — glTF 2.0 into one plain scene (the Khronos glTF 2.0 specification and the ratified extensions'
//! own specifications). Ported from `modelcraft-v0.16.0/app/io/gltf-read.js` (shipped unchanged by ModelCraft; the
//! `readGltf` reader is the one every app that opens glTF uses, `gltf.rs` being the older io.js importer).
//!
//! The file is untrusted: every index, offset, stride and count is checked against what it points at, sizes are capped
//! ([`Limits`]), nothing is evaluated. The scene stays in glTF's own terms: metres, Y up, column-major matrices, linear
//! colours. [`Scene::to_json`] gives the JS object's shape (typed arrays as arrays; Infinity and NaN as null, as
//! `JSON.stringify` writes them).
//!
//! Differences from the JS, all of them where the JS leaves the language's own rules to the engine:
//! * `readGltf` is `async` there only because its three callbacks (`resolve`, `draco`, `meshopt`) may be; here they are
//!   plain closures and [`read_gltf`] is synchronous. `meshopt` is the decoder itself (`decodeGltfBuffer`), not a factory
//!   (the `ready` promise has no meaning here).
//! * JSON text is read by serde_json: numbers beyond ±1.8e308 (V8: ±Infinity), lone surrogate escapes and nesting beyond
//!   128 levels make a file "broken JSON" here.
//! * A `componentType`, `type`, `mode` or `filter` that names a property of `Object.prototype` (`constructor`,
//!   `toString` …) is an unknown type here (V8 reads the inherited function and fails later on a TypeError).
//! * `str()` cuts by UTF-16 code units as JS does; a cut through a surrogate pair gives U+FFFD here (JS keeps the lone
//!   surrogate).
//! * Base64 data is decoded the way Node's `Buffer.from(s, 'base64')` does (the browser branch, `atob`, is not ported).
//! * An accessor's numbers are kept as f32 (floats and normalised values), u32 or i32, as the typed arrays are.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::i18n::t;
use crate::jsx::{arr, at_key, base64_node, fin, get, int, str as jstr_of, to_js_string, truthy};

const GLB_MAGIC: u32 = 0x4654_6c67;
const CHUNK_JSON: u32 = 0x4e4f_534a;
const CHUNK_BIN: u32 = 0x004e_4942;

/// The sizes a file may reach (JS `LIMITS`; every value a JS number).
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    /// every number read from accessors together (≈ 512 MB as floats)
    pub numbers: f64,
    /// one accessor's numbers
    pub accessor: f64,
    pub nodes: f64,
    pub meshes: f64,
    pub primitives: f64,
    pub materials: f64,
    pub images: f64,
    pub image_bytes: f64,
    pub animations: f64,
    pub depth: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            numbers: 134_217_728.0,
            accessor: 67_108_864.0,
            nodes: 200_000.0,
            meshes: 50_000.0,
            primitives: 100_000.0,
            materials: 20_000.0,
            images: 4096.0,
            image_bytes: 268_435_456.0,
            animations: 4096.0,
            depth: 128.0,
        }
    }
}

/// Extensions this reader understands (others listed as required make the file refused, as the spec asks).
pub const SUPPORTED: &[&str] = &[
    "KHR_materials_pbrSpecularGlossiness",
    "KHR_materials_unlit",
    "KHR_materials_emissive_strength",
    "KHR_materials_ior",
    "KHR_materials_transmission",
    "KHR_materials_volume",
    "KHR_materials_clearcoat",
    "KHR_materials_sheen",
    "KHR_materials_specular",
    "KHR_materials_iridescence",
    "KHR_materials_anisotropy",
    "KHR_materials_dispersion",
    "KHR_materials_variants",
    "KHR_texture_transform",
    "KHR_lights_punctual",
    "KHR_mesh_quantization",
    "EXT_mesh_gpu_instancing",
    "KHR_draco_mesh_compression",
    "EXT_meshopt_compression",
    "KHR_meshopt_compression",
    "EXT_texture_webp",
];
/// Metadata extensions: nothing to read for the model, nothing to say.
const METADATA: &[&str] = &["KHR_xmp", "KHR_xmp_json_ld"];

/// `GltfError(code, message)`: `not_gltf | damaged | too_big | unsupported | missing`, or `uri_error` (the JS lets the
/// `URIError` of a malformed percent escape in a data URI out as it is). `key` and `vars` are what `t()` was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct GltfError {
    pub code: &'static str,
    pub key: &'static str,
    pub vars: Vec<(String, Value)>,
    /// `t(key, vars)`
    pub message: String,
}

impl GltfError {
    fn new(code: &'static str, key: &'static str, vars: &[(&str, &str)]) -> Self {
        GltfError {
            code,
            key,
            vars: vars.iter().map(|(a, b)| ((*a).to_string(), Value::String((*b).to_string()))).collect(),
            message: t(key, vars),
        }
    }
    fn too_big() -> Self {
        Self::new("too_big", "gltf.too_big", &[])
    }
    fn extension(name: &str) -> Self {
        Self::new("unsupported", "gltf.extension", &[("name", name)])
    }
    fn missing(file: &str) -> Self {
        Self::new("missing", "gltf.missing", &[("file", file)])
    }
    fn version(v: &str) -> Self {
        Self::new("unsupported", "gltf.version", &[("version", v)])
    }
    /// A .glb of another version: the JS fills the number itself in.
    fn version_num(v: u32) -> Self {
        let mut e = Self::new("unsupported", "gltf.version", &[("version", &v.to_string())]);
        e.vars = vec![("version".to_string(), json!(v))];
        e
    }
    fn uri() -> Self {
        GltfError { code: "uri_error", key: "", vars: Vec::new(), message: "URI malformed".to_string() }
    }
}

fn damaged(why: &str) -> GltfError {
    GltfError::new("damaged", "gltf.damaged", &[("why", why)])
}

type R<T> = Result<T, GltfError>;

// ---------------------------------------------------------------------------------------------------- JS helpers

/// `x && typeof x === 'object' && !Array.isArray(x)`
fn is_obj(x: Option<&Value>) -> bool {
    matches!(x, Some(Value::Object(_)))
}
/// `vec(x, n, d)`: an array of n finite numbers, else d.
fn vecn<const N: usize>(x: Option<&Value>, d: [f64; N]) -> [f64; N] {
    if let Some(Value::Array(a)) = x {
        if a.len() == N {
            let mut out = [0.0; N];
            for (o, v) in out.iter_mut().zip(a) {
                match v {
                    Value::Number(n) => *o = n.as_f64().unwrap_or(f64::NAN),
                    _ => return d,
                }
            }
            return out;
        }
    }
    d
}
/// `idx(x, n)`: an integer in 0 … n - 1, else None.
fn idx(x: Option<&Value>, n: usize) -> Option<usize> {
    let v = int(x)?;
    if v >= 0.0 && v < n as f64 { crate::num::index(v) } else { None }
}
/// `s.length` in UTF-16 code units, and `s.slice(0, max)`.
fn slice16(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut n = 0usize;
    for c in s.chars() {
        let w = c.len_utf16();
        if n + w > max {
            if n < max {
                out.push('\u{fffd}');
            }
            break;
        }
        out.push(c);
        n += w;
    }
    out
}
/// `str(x, max)`: text with control characters made spaces, cut to max UTF-16 units; '' for a non-string.
fn jstr(x: Option<&Value>, max: usize) -> String {
    match jstr_of(x) {
        Some(s) => slice16(&s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect::<String>(), max),
        None => String::new(),
    }
}
/// `str(x, max) || fallback`
fn jstr_or(x: Option<&Value>, max: usize, fallback: impl FnOnce() -> String) -> String {
    let s = jstr(x, max);
    if s.is_empty() { fallback() } else { s }
}
/// The string `obj[x]` converts x to.
fn key_str(x: Option<&Value>) -> String {
    to_js_string(x)
}
/// `x ?? d` for an absent or null JSON value.
fn nullish(x: Option<&Value>) -> Option<&Value> {
    x.filter(|v| !v.is_null())
}
/// `String(e?.message || e).slice(0, 80)`
fn msg80(s: &str) -> String {
    slice16(s, 80)
}

/// `decodeURIComponent` (None: it throws a URIError).
fn decode_uri_component(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let hex = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let byte_at = |i: usize| -> Option<u8> {
        if b.get(i) != Some(&b'%') {
            return None;
        }
        Some(hex(*b.get(i + 1)?)? * 16 + hex(*b.get(i + 2)?)?)
    };
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' {
            out.push(b[i]);
            i += 1;
            continue;
        }
        let first = byte_at(i)?;
        i += 3;
        if first < 0x80 {
            out.push(first);
            continue;
        }
        let n = if first & 0xe0 == 0xc0 {
            2
        } else if first & 0xf0 == 0xe0 {
            3
        } else if first & 0xf8 == 0xf0 {
            4
        } else {
            return None;
        };
        let mut seq = vec![first];
        for _ in 1..n {
            let c = byte_at(i)?;
            if c & 0xc0 != 0x80 {
                return None;
            }
            seq.push(c);
            i += 3;
        }
        std::str::from_utf8(&seq).ok()?;
        out.extend_from_slice(&seq);
    }
    String::from_utf8(out).ok()
}

/// A data: URI → bytes, `Ok(None)` when it isn't one (`/^data:([^;,]*)(;base64)?,(.*)$/s`).
pub fn data_uri(uri: &str) -> R<Option<Vec<u8>>> {
    let Some(rest) = uri.strip_prefix("data:") else { return Ok(None) };
    let rest = rest.trim_start_matches(|c| c != ';' && c != ',');
    if let Some(data) = rest.strip_prefix(";base64,") {
        return Ok(Some(base64_node(data)));
    }
    if let Some(data) = rest.strip_prefix(',') {
        return match decode_uri_component(data) {
            Some(s) => Ok(Some(s.into_bytes())),
            None => Err(GltfError::uri()),
        };
    }
    Ok(None)
}

/// An external URI as a plain relative file name (percent-decoded; no scheme, no going up).
pub fn safe_uri(uri: &str) -> String {
    let u = decode_uri_component(uri).unwrap_or_else(|| uri.to_string());
    let mut u = u.replace('\\', "/");
    while let Some(r) = u.strip_prefix("./") {
        u = r.to_string();
    }
    u
}

/// The picture format of some bytes (PNG, JPEG, WebP, KTX2), or None.
pub fn sniff_image(b: &[u8]) -> Option<&'static str> {
    if b.len() < 12 {
        return None;
    }
    if b[0] == 0x89 && b[1] == 0x50 && b[2] == 0x4e && b[3] == 0x47 {
        return Some("image/png");
    }
    if b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff {
        return Some("image/jpeg");
    }
    if b[0] == 0x52 && b[1] == 0x49 && b[2] == 0x46 && b[3] == 0x46 && b[8] == 0x57 && b[9] == 0x45 && b[10] == 0x42 && b[11] == 0x50 {
        return Some("image/webp");
    }
    if b[0] == 0xab && b[1] == 0x4b && b[2] == 0x54 && b[3] == 0x58 {
        return Some("image/ktx2");
    }
    None
}

/// `JSON.parse(new TextDecoder().decode(bytes))` (the decoder drops a leading byte-order mark).
fn json_of(b: &[u8]) -> Option<Value> {
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b);
    serde_json::from_str::<Value>(&String::from_utf8_lossy(b)).ok()
}

fn u32_at(u8s: &[u8], o: usize) -> Option<u32> {
    let s = u8s.get(o..o.checked_add(4)?)?;
    Some(u32::from_le_bytes([*s.first()?, *s.get(1)?, *s.get(2)?, *s.get(3)?]))
}

/// Split a .glb into its JSON and binary chunk, or read a .gltf's JSON.
pub fn parse_container(u8s: &[u8]) -> R<(Value, Option<&[u8]>)> {
    let mut bin: Option<&[u8]> = None;
    let json: Value = if u8s.len() >= 12 && u32_at(u8s, 0) == Some(GLB_MAGIC) {
        let v = u32_at(u8s, 4).unwrap_or(0);
        if v != 2 {
            return Err(GltfError::version_num(v));
        }
        let total = (u32_at(u8s, 8).unwrap_or(0) as usize).min(u8s.len());
        let mut o = 12usize;
        let mut first = true;
        let mut found: Option<Value> = None;
        while o + 8 <= total {
            let len = u32_at(u8s, o).unwrap_or(0) as usize;
            let ty = u32_at(u8s, o + 4).unwrap_or(0);
            if o + 8 + len > total {
                return Err(damaged("a chunk runs past the end"));
            }
            let data = u8s.get(o + 8..o + 8 + len).unwrap_or(&[]);
            if first && ty != CHUNK_JSON {
                return Err(damaged("the first chunk is not JSON"));
            }
            if ty == CHUNK_JSON && found.is_none() {
                match json_of(data) {
                    Some(j) => found = Some(j),
                    None => return Err(damaged("its JSON is broken")),
                }
            } else if ty == CHUNK_BIN && bin.is_none() {
                bin = Some(data);
            }
            first = false;
            o += 8 + len;
        }
        found.ok_or_else(|| damaged("no JSON chunk"))?
    } else {
        let stripped = u8s.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(u8s);
        let text_full = String::from_utf8_lossy(stripped);
        let text: &str = text_full.strip_prefix('\u{feff}').unwrap_or(&text_full);
        if !text.trim_start_matches(crate::num::is_space).starts_with('{') {
            return Err(GltfError::new("not_gltf", "gltf.not_gltf", &[]));
        }
        serde_json::from_str::<Value>(text).map_err(|_| damaged("its JSON is broken"))?
    };
    let asset = get(Some(&json), "asset");
    let ok = is_obj(Some(&json)) && is_obj(asset) && {
        let v = get(asset, "version");
        let s = if truthy(v) { to_js_string(v) } else { String::new() };
        s.split('.').next() == Some("2")
    };
    if !ok {
        let shown = if is_obj(asset) { slice16(&to_js_string(get(asset, "version")), 10) } else { "?".to_string() };
        return Err(GltfError::version(&shown));
    }
    Ok((json, bin))
}

/// A node's local matrix (column-major) from the rotation quaternion, translation and scale (`trs`).
pub fn trs(tr: [f64; 3], r: [f64; 4], s: [f64; 3]) -> [f64; 16] {
    let l = cc_m3d::js::or(cc_m3d::js::hypot(&r), 1.0);
    let (x, y, z, w) = (r[0] / l, r[1] / l, r[2] / l, r[3] / l);
    [
        (1.0 - 2.0 * (y * y + z * z)) * s[0],
        (2.0 * (x * y + z * w)) * s[0],
        (2.0 * (x * z - y * w)) * s[0],
        0.0,
        (2.0 * (x * y - z * w)) * s[1],
        (1.0 - 2.0 * (x * x + z * z)) * s[1],
        (2.0 * (y * z + x * w)) * s[1],
        0.0,
        (2.0 * (x * z + y * w)) * s[2],
        (2.0 * (y * z - x * w)) * s[2],
        (1.0 - 2.0 * (x * x + y * y)) * s[2],
        0.0,
        tr[0],
        tr[1],
        tr[2],
        1.0,
    ]
}

const IDENT: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn node_matrix(n: Option<&Value>, i: usize) -> R<[f64; 16]> {
    if let Some(m) = get(n, "matrix") {
        if let Value::Array(a) = m {
            if a.len() == 16 && a.iter().all(|v| matches!(v, Value::Number(_))) {
                return Ok(vecn(Some(m), IDENT));
            }
        }
        return Err(damaged(&format!("node {i} has a bad matrix")));
    }
    Ok(trs(vecn(get(n, "translation"), [0.0; 3]), vecn(get(n, "rotation"), [0.0, 0.0, 0.0, 1.0]), vecn(get(n, "scale"), [1.0; 3])))
}

// ---------------------------------------------------------------------------------------------------- the scene

/// The numbers of an accessor: floats (and normalised values) as the Float32Array they are, the others as their own type.
#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    F32(Vec<f32>),
    U32(Vec<u32>),
    I32(Vec<i32>),
}

impl Data {
    pub fn len(&self) -> usize {
        match self {
            Data::F32(v) => v.len(),
            Data::U32(v) => v.len(),
            Data::I32(v) => v.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// `Float32Array.from(data)`
    fn floats(&self) -> Vec<f32> {
        match self {
            Data::F32(v) => v.clone(),
            Data::U32(v) => v.iter().map(|x| *x as f32).collect(),
            Data::I32(v) => v.iter().map(|x| *x as f32).collect(),
        }
    }
    /// `Uint16Array.from(data)`
    fn u16s(&self) -> Vec<u16> {
        match self {
            Data::F32(v) => v.iter().map(|x| to_uint(f64::from(*x), 65536.0) as u16).collect(),
            Data::U32(v) => v.iter().map(|x| *x as u16).collect(),
            Data::I32(v) => v.iter().map(|x| *x as u16).collect(),
        }
    }
    /// `Uint32Array.from(data)`
    fn u32s(&self) -> Vec<u32> {
        match self {
            Data::F32(v) => v.iter().map(|x| to_uint(f64::from(*x), 4_294_967_296.0) as u32).collect(),
            Data::U32(v) => v.clone(),
            Data::I32(v) => v.iter().map(|x| *x as u32).collect(),
        }
    }
}

/// ToUint16 / ToUint32 of a number: truncate, then modulo 2^n.
fn to_uint(x: f64, modulus: f64) -> f64 {
    if !x.is_finite() { 0.0 } else { x.trunc().rem_euclid(modulus) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub version: String,
    pub generator: String,
    pub copyright: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TexTransform {
    pub offset: [f64; 2],
    pub rotation: f64,
    pub scale: [f64; 2],
}
/// `{ texture, texCoord, transform, scale | strength }`
#[derive(Clone, Debug, PartialEq)]
pub struct TexRef {
    pub texture: usize,
    pub tex_coord: u8,
    pub transform: Option<TexTransform>,
    pub scale: Option<f64>,
    pub strength: Option<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    pub thickness: f64,
    pub thickness_tex: Option<TexRef>,
    pub attenuation_distance: f64,
    pub attenuation_color: [f64; 3],
}
#[derive(Clone, Debug, PartialEq)]
pub struct Clearcoat {
    pub factor: f64,
    pub tex: Option<TexRef>,
    pub roughness: f64,
    pub roughness_tex: Option<TexRef>,
    pub normal_tex: Option<TexRef>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Sheen {
    pub color: [f64; 3],
    pub color_tex: Option<TexRef>,
    pub roughness: f64,
    pub roughness_tex: Option<TexRef>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Specular {
    pub factor: f64,
    pub tex: Option<TexRef>,
    pub color: [f64; 3],
    pub color_tex: Option<TexRef>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Iridescence {
    pub factor: f64,
    pub tex: Option<TexRef>,
    pub ior: f64,
    pub thickness_min: f64,
    pub thickness_max: f64,
    pub thickness_tex: Option<TexRef>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Anisotropy {
    pub strength: f64,
    pub rotation: f64,
    pub tex: Option<TexRef>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub base_color: [f64; 4],
    pub base_color_tex: Option<TexRef>,
    pub metallic: f64,
    pub roughness: f64,
    pub metallic_roughness_tex: Option<TexRef>,
    pub normal_tex: Option<TexRef>,
    pub occlusion_tex: Option<TexRef>,
    pub emissive: [f64; 3],
    pub emissive_tex: Option<TexRef>,
    pub emissive_strength: f64,
    /// OPAQUE | MASK | BLEND
    pub alpha_mode: &'static str,
    pub alpha_cutoff: f64,
    pub double_sided: bool,
    pub unlit: bool,
    pub ior: f64,
    pub transmission: f64,
    pub transmission_tex: Option<TexRef>,
    pub volume: Option<Volume>,
    pub clearcoat: Option<Clearcoat>,
    pub sheen: Option<Sheen>,
    pub specular: Option<Specular>,
    pub iridescence: Option<Iridescence>,
    pub anisotropy: Option<Anisotropy>,
    pub dispersion: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub positions: Option<Vec<f32>>,
    pub normals: Option<Vec<f32>>,
    pub tangents: Option<Vec<f32>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Primitive {
    pub mode: u8,
    pub material: Option<usize>,
    pub positions: Vec<f32>,
    pub normals: Option<Vec<f32>>,
    pub tangents: Option<Vec<f32>>,
    /// TEXCOORD_n (None: the attribute is not there)
    pub uvs: Vec<Option<Vec<f32>>>,
    /// RGBA
    pub colors: Vec<Vec<f32>>,
    pub joints: Vec<Vec<u16>>,
    pub weights: Vec<Vec<f32>>,
    pub indices: Option<Vec<u32>>,
    /// vertices
    pub count: usize,
    pub targets: Vec<Target>,
    pub draco: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub weights: Vec<f64>,
    pub primitives: Vec<Primitive>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Instances {
    pub count: usize,
    pub t: Option<Vec<f32>>,
    pub r: Option<Vec<f32>>,
    pub s: Option<Vec<f32>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub matrix: [f64; 16],
    pub mesh: Option<usize>,
    pub camera: Option<usize>,
    pub light: Option<usize>,
    pub skin: Option<usize>,
    pub children: Vec<usize>,
    pub weights: Option<Vec<f64>>,
    pub instances: Option<Instances>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub image: Option<usize>,
    pub sampler: Option<usize>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Sampler {
    /// the file's value, whatever it is (null when absent)
    pub mag_filter: Value,
    pub min_filter: Value,
    pub wrap_s: f64,
    pub wrap_t: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Camera {
    Orthographic { name: String, xmag: f64, ymag: f64, znear: f64, zfar: f64 },
    Perspective { name: String, yfov: f64, aspect: Option<f64>, znear: f64, zfar: f64 },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub name: String,
    /// directional | point | spot
    pub kind: &'static str,
    pub color: [f64; 3],
    pub intensity: f64,
    pub range: f64,
    pub inner: f64,
    pub outer: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    pub name: String,
    pub joints: Vec<usize>,
    pub ibm: Option<Vec<f32>>,
    pub skeleton: Option<usize>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub node: usize,
    /// translation | rotation | scale | weights
    pub path: &'static str,
    pub sampler: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct AnimSampler {
    pub input: Vec<f32>,
    pub output: Vec<f32>,
    /// LINEAR | STEP | CUBICSPLINE
    pub interpolation: &'static str,
    pub size: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub name: String,
    pub channels: Vec<Channel>,
    pub samplers: Vec<AnimSampler>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SceneRec {
    pub name: String,
    pub nodes: Vec<usize>,
}
/// What a reader says it left out: the words are `t(key, vars)`; the same words are one entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub key: &'static str,
    pub name: Option<String>,
    pub n: usize,
}
impl Note {
    /// The text `t()` makes of it.
    pub fn text(&self) -> String {
        match &self.name {
            Some(n) => t(self.key, &[("name", n)]),
            None => t(self.key, &[]),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub asset: Asset,
    pub extensions_used: Vec<String>,
    pub extensions_required: Vec<String>,
    pub scene: Option<usize>,
    pub scenes: Vec<SceneRec>,
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub images: Vec<Option<Image>>,
    pub samplers: Vec<Sampler>,
    pub cameras: Vec<Camera>,
    pub lights: Vec<Light>,
    pub skins: Vec<Skin>,
    pub animations: Vec<Animation>,
    pub notes: Vec<Note>,
}

/// What `draco(bytes, attrs, kinds)` gives back.
#[derive(Clone, Debug)]
pub struct DracoAttr {
    pub data: Data,
    pub nc: usize,
}
#[derive(Clone, Debug)]
pub struct DracoOut {
    pub indices: Vec<u32>,
    pub points: usize,
    pub attrs: HashMap<String, DracoAttr>,
}
/// What a Draco attribute is read as: `'f32'` or `'u16'` (JOINTS_n).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DracoKind {
    F32,
    U16,
}

pub type ResolveFn<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;
pub type DracoFn<'a> = &'a dyn Fn(&[u8], &[(String, i64, DracoKind)]) -> Result<DracoOut, String>;
/// `decodeGltfBuffer(out, count, stride, source, mode, filter)`
pub type MeshoptFn<'a> = &'a dyn Fn(&mut [u8], usize, usize, &[u8], &str, &str) -> Result<(), String>;

/// The options of [`read_gltf`] (JS `{ resolve, draco, meshopt, limits }`).
#[derive(Default)]
pub struct Opts<'a> {
    /// external buffers and images of a .gltf (None: not there)
    pub resolve: Option<ResolveFn<'a>>,
    /// KHR_draco_mesh_compression; absent: such files are refused
    pub draco: Option<DracoFn<'a>>,
    /// EXT / KHR_meshopt_compression; absent: refused
    pub meshopt: Option<MeshoptFn<'a>>,
    pub limits: Option<Limits>,
}

// ---------------------------------------------------------------------------------------------------- the reader

struct View {
    buf: usize,
    start: usize,
    end: usize,
    owned: Option<Vec<u8>>,
    stride: f64,
}

struct Acc {
    data: Rc<Data>,
    count: usize,
    nc: usize,
    /// the file's `type` when it is a string
    ty: Option<String>,
    /// the file's `componentType` when it is a number
    component_type: Option<f64>,
}

struct Ctx<'a> {
    buffers: Vec<Cow<'a, [u8]>>,
    views: Vec<View>,
    acc_in: &'a [Value],
    limits: Limits,
    budget: f64,
    cache: HashMap<String, Rc<Acc>>,
}

impl Ctx<'_> {
    fn view_bytes<'b>(&'b self, v: &'b View) -> &'b [u8] {
        match &v.owned {
            Some(o) => o.as_slice(),
            None => self.buffers.get(v.buf).and_then(|b| b.get(v.start..v.end)).unwrap_or(&[]),
        }
    }
    fn view_at(&self, x: Option<&Value>) -> Option<&View> {
        idx(x, self.views.len()).and_then(|i| self.views.get(i))
    }
}

/// `COMP[componentType]`: size in bytes and signedness-free code.
fn comp_of(x: Option<&Value>) -> Option<(usize, u32)> {
    let k = key_str(x);
    let code: u32 = match k.as_str() {
        "5120" => 5120,
        "5121" => 5121,
        "5122" => 5122,
        "5123" => 5123,
        "5125" => 5125,
        "5126" => 5126,
        _ => return None,
    };
    Some((
        match code {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        },
        code,
    ))
}
fn ncomp_of(x: Option<&Value>) -> Option<usize> {
    let k = key_str(x);
    Some(match k.as_str() {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        _ => return None,
    })
}

/// A little-endian number out of bytes.
fn read_num(b: &[u8], at: usize, code: u32) -> Option<f64> {
    Some(match code {
        5120 => f64::from(i8::from_le_bytes([*b.get(at)?])),
        5121 => f64::from(*b.get(at)?),
        5122 => f64::from(i16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])),
        5123 => f64::from(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])),
        5125 => f64::from(u32::from_le_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?])),
        _ => f64::from(f32::from_le_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?])),
    })
}

/// A typed array being filled.
enum Out {
    F(Vec<f32>),
    U(Vec<u32>),
    S(Vec<i32>),
}
impl Out {
    fn put(&mut self, i: usize, v: f64) {
        match self {
            Out::F(a) => {
                if let Some(s) = a.get_mut(i) {
                    *s = v as f32;
                }
            }
            Out::U(a) => {
                if let Some(s) = a.get_mut(i) {
                    *s = v as u32;
                }
            }
            Out::S(a) => {
                if let Some(s) = a.get_mut(i) {
                    *s = v as i32;
                }
            }
        }
    }
}

impl Ctx<'_> {
    /// → the accessor's numbers (`accessor(ai, what)`)
    fn accessor(&mut self, ai: Option<&Value>, what: &str) -> R<Rc<Acc>> {
        let ck = match ai {
            Some(Value::Number(n)) => format!("n{}", cc_m3d::js::num_str(n.as_f64().unwrap_or(f64::NAN))),
            Some(Value::String(s)) => format!("s{s}"),
            Some(v) => format!("o{}", std::ptr::from_ref(v).addr()),
            None => "u".to_string(),
        };
        if let Some(r) = self.cache.get(&ck) {
            return Ok(Rc::clone(r));
        }
        let acc_in = self.acc_in;
        let a = at_key(acc_in, ai);
        if !is_obj(a) {
            return Err(damaged(&format!("{what} names a missing accessor")));
        }
        let ai_s = to_js_string(ai);
        let ct = comp_of(get(a, "componentType"));
        let nc = ncomp_of(get(a, "type"));
        let (Some((size, code)), Some(nc)) = (ct, nc) else {
            return Err(damaged(&format!("accessor {ai_s} has an unknown type")));
        };
        let ct_num = int_or_num(get(a, "componentType"));
        let count = match int(get(a, "count")) {
            Some(c) if c >= 1.0 => c,
            _ => return Err(damaged(&format!("accessor {ai_s} has a bad count"))),
        };
        let n = count * nc as f64;
        if n > self.limits.accessor {
            return Err(GltfError::too_big());
        }
        self.budget -= n;
        if self.budget < 0.0 {
            return Err(GltfError::too_big());
        }
        let is_f32 = ct_num == Some(5126.0);
        let norm = get(a, "normalized") == Some(&Value::Bool(true)) && ct_num != Some(5126.0) && ct_num != Some(5125.0);
        let count_u = count as usize;
        let n_u = n as usize;
        let mut out = if norm || is_f32 {
            Out::F(vec![0.0; n_u])
        } else if ct_num == Some(5120.0) || ct_num == Some(5122.0) {
            Out::S(vec![0; n_u])
        } else {
            Out::U(vec![0; n_u])
        };
        let scale = match code {
            5120 => 127.0,
            5121 => 255.0,
            5122 => 32767.0,
            _ => 65535.0,
        };
        let signed = ct_num == Some(5120.0) || ct_num == Some(5122.0);
        let ty = jstr_of(get(a, "type"));
        let ty_s = ty.unwrap_or("");
        let rows: usize = match ty_s {
            "MAT2" => 2,
            "MAT3" => 3,
            "MAT4" => 4,
            _ => nc,
        };
        let cols = nc / rows;
        let col_bytes =
            if (ty_s == "MAT2" && size == 1) || (ty_s == "MAT3" && size <= 2) { (rows * size).div_ceil(4) * 4 } else { rows * size };
        let el_bytes = cols * col_bytes;
        let read_into = |bytes: &[u8], stride: f64, off: Option<&Value>, cnt: usize, put: &mut dyn FnMut(usize, usize, f64)| -> R<()> {
            let st = if stride != 0.0 { stride } else { el_bytes as f64 };
            let off_v = match nullish(off) {
                None => Some(0.0),
                Some(v) => int(Some(v)),
            };
            let bad = || damaged(&format!("accessor {ai_s} runs past its buffer view"));
            let Some(o) = off_v else { return Err(bad()) };
            if o < 0.0 || o % (size as f64) != 0.0 || (cnt != 0 && o + st * (cnt as f64 - 1.0) + el_bytes as f64 > bytes.len() as f64) {
                return Err(bad());
            }
            let (o, st) = (o as usize, st as usize);
            for i in 0..cnt {
                for c in 0..cols {
                    for r in 0..rows {
                        let at = o + i * st + c * col_bytes + r * size;
                        let mut v = read_num(bytes, at, code).ok_or_else(bad)?;
                        if norm {
                            v = if signed { cc_m3d::js::max(v / scale, -1.0) } else { v / scale };
                        }
                        put(i, c * rows + r, v);
                    }
                }
            }
            Ok(())
        };
        if let Some(bv) = get(a, "bufferView") {
            let Some(v) = self.view_at(Some(bv)) else {
                return Err(damaged(&format!("accessor {ai_s} names a missing buffer view")));
            };
            let (bytes, stride) = (self.view_bytes(v), v.stride);
            read_into(bytes, stride, get(a, "byteOffset"), count_u, &mut |i, k, val| out.put(i * nc + k, val))?;
        }
        if let Some(s) = get(a, "sparse") {
            let sc = int(get(Some(s), "count"));
            let (si, sv) = (get(Some(s), "indices"), get(Some(s), "values"));
            let ok = is_obj(Some(s)) && sc.is_some_and(|c| c >= 1.0 && c <= count) && is_obj(si) && is_obj(sv);
            if !ok {
                return Err(damaged(&format!("accessor {ai_s} has a broken sparse part")));
            }
            let sc = sc.unwrap_or(1.0) as usize;
            let it = comp_of(get(si, "componentType"));
            let it_num = int_or_num(get(si, "componentType"));
            let (Some((isize, icode)), true) = (it, matches!(it_num, Some(5121.0 | 5123.0 | 5125.0))) else {
                return Err(damaged(&format!("accessor {ai_s} has bad sparse indices")));
            };
            let (iv, vv) = (self.view_at(get(si, "bufferView")), self.view_at(get(sv, "bufferView")));
            let (Some(iv), Some(vv)) = (iv, vv) else {
                return Err(damaged(&format!("accessor {ai_s} sparse part names a missing buffer view")));
            };
            let io = match nullish(get(si, "byteOffset")) {
                None => Some(0.0),
                Some(v) => int(Some(v)),
            };
            let ib = self.view_bytes(iv);
            let io = match io {
                Some(io) if io >= 0.0 && io + sc as f64 * isize as f64 <= ib.len() as f64 => io as usize,
                _ => return Err(damaged(&format!("accessor {ai_s} sparse indices run past their view"))),
            };
            let mut at: Vec<u32> = Vec::with_capacity(sc);
            for i in 0..sc {
                let v = read_num(ib, io + i * isize, icode).unwrap_or(0.0) as u32;
                if v as usize >= count_u || (i > 0 && v <= at[i - 1]) {
                    return Err(damaged(&format!("accessor {ai_s} sparse indices are out of order or range")));
                }
                at.push(v);
            }
            let (vb, vo) = (self.view_bytes(vv), get(sv, "byteOffset"));
            read_into(vb, 0.0, vo, sc, &mut |i, k, val| {
                if let Some(p) = at.get(i) {
                    out.put(*p as usize * nc + k, val);
                }
            })?;
        }
        let data = match out {
            Out::F(v) => Data::F32(v),
            Out::U(v) => Data::U32(v),
            Out::S(v) => Data::I32(v),
        };
        let r = Rc::new(Acc { data: Rc::new(data), count: count_u, nc, ty: ty.map(str::to_string), component_type: ct_num });
        self.cache.insert(ck, Rc::clone(&r));
        Ok(r)
    }
}

/// A JSON number's value (None for anything else): the JS compares `componentType` with `===` to numbers.
fn int_or_num(x: Option<&Value>) -> Option<f64> {
    crate::jsx::num(x)
}

struct Notes(Vec<Note>);
impl Notes {
    fn add(&mut self, key: &'static str, name: Option<String>) {
        match self.0.iter_mut().find(|n| n.key == key && n.name == name) {
            Some(n) => n.n += 1,
            None => self.0.push(Note { key, name, n: 1 }),
        }
    }
}

fn tex_ref(ti: Option<&Value>, extra: &str, n_tex: usize) -> Option<TexRef> {
    if !is_obj(ti) {
        return None;
    }
    let t2 = idx(get(ti, "index"), n_tex)?;
    let tt = get(get(ti, "extensions"), "KHR_texture_transform");
    let transform = if is_obj(tt) {
        Some(TexTransform {
            offset: vecn(get(tt, "offset"), [0.0; 2]),
            rotation: fin(get(tt, "rotation"), 0.0),
            scale: vecn(get(tt, "scale"), [1.0; 2]),
        })
    } else {
        None
    };
    let tc = if is_obj(tt) && int(get(tt, "texCoord")).is_some() {
        int(get(tt, "texCoord")).unwrap_or(0.0)
    } else {
        int(get(ti, "texCoord")).unwrap_or(0.0)
    };
    let mut r =
        TexRef { texture: t2, tex_coord: cc_m3d::js::min(7.0, cc_m3d::js::max(0.0, tc)) as u8, transform, scale: None, strength: None };
    if extra == "scale" {
        r.scale = Some(fin(get(ti, "scale"), 1.0));
    }
    if extra == "strength" {
        r.strength = Some(fin(get(ti, "strength"), 1.0));
    }
    Some(r)
}

fn read_material(m: Option<&Value>, i: usize, n_tex: usize, notes: &mut Notes) -> Material {
    let m = if is_obj(m) { m } else { None };
    let p = get(m, "pbrMetallicRoughness").filter(|v| is_obj(Some(v)));
    let x = get(m, "extensions").filter(|v| is_obj(Some(v)));
    let tr = |v: Option<&Value>, e: &str| tex_ref(v, e, n_tex);
    let alpha = match jstr_of(get(m, "alphaMode")) {
        Some("MASK") => "MASK",
        Some("BLEND") => "BLEND",
        _ => "OPAQUE",
    };
    let mut mat = Material {
        name: jstr_or(get(m, "name"), 120, || format!("Material {i}")),
        base_color: vecn(get(p, "baseColorFactor"), [1.0; 4]),
        base_color_tex: tr(get(p, "baseColorTexture"), ""),
        metallic: fin(get(p, "metallicFactor"), 1.0),
        roughness: fin(get(p, "roughnessFactor"), 1.0),
        metallic_roughness_tex: tr(get(p, "metallicRoughnessTexture"), ""),
        normal_tex: tr(get(m, "normalTexture"), "scale"),
        occlusion_tex: tr(get(m, "occlusionTexture"), "strength"),
        emissive: vecn(get(m, "emissiveFactor"), [0.0; 3]),
        emissive_tex: tr(get(m, "emissiveTexture"), ""),
        emissive_strength: 1.0,
        alpha_mode: alpha,
        alpha_cutoff: fin(get(m, "alphaCutoff"), 0.5),
        double_sided: get(m, "doubleSided") == Some(&Value::Bool(true)),
        unlit: is_obj(get(x, "KHR_materials_unlit")),
        ior: 1.5,
        transmission: 0.0,
        transmission_tex: None,
        volume: None,
        clearcoat: None,
        sheen: None,
        specular: None,
        iridescence: None,
        anisotropy: None,
        dispersion: 0.0,
    };
    let sg = get(x, "KHR_materials_pbrSpecularGlossiness");
    if is_obj(sg) {
        // archived extension: kept as the closest metal/rough reading
        mat.base_color = vecn(get(sg, "diffuseFactor"), [1.0; 4]);
        mat.base_color_tex = tr(get(sg, "diffuseTexture"), "");
        mat.metallic = 0.0;
        mat.roughness = 1.0 - fin(get(sg, "glossinessFactor"), 1.0);
        mat.specular = Some(Specular {
            factor: 1.0,
            tex: None,
            color: vecn(get(sg, "specularFactor"), [1.0; 3]),
            color_tex: tr(get(sg, "specularGlossinessTexture"), ""),
        });
    }
    let e = get(x, "KHR_materials_emissive_strength");
    if is_obj(e) {
        mat.emissive_strength = cc_m3d::js::max(0.0, fin(get(e, "emissiveStrength"), 1.0));
    }
    let e = get(x, "KHR_materials_ior");
    if is_obj(e) {
        mat.ior = fin(get(e, "ior"), 1.5);
    }
    let e = get(x, "KHR_materials_transmission");
    if is_obj(e) {
        mat.transmission = fin(get(e, "transmissionFactor"), 0.0);
        mat.transmission_tex = tr(get(e, "transmissionTexture"), "");
    }
    let vo = get(x, "KHR_materials_volume");
    if is_obj(vo) {
        mat.volume = Some(Volume {
            thickness: fin(get(vo, "thicknessFactor"), 0.0),
            thickness_tex: tr(get(vo, "thicknessTexture"), ""),
            attenuation_distance: fin(get(vo, "attenuationDistance"), f64::INFINITY),
            attenuation_color: vecn(get(vo, "attenuationColor"), [1.0; 3]),
        });
    }
    let cc = get(x, "KHR_materials_clearcoat");
    if is_obj(cc) {
        mat.clearcoat = Some(Clearcoat {
            factor: fin(get(cc, "clearcoatFactor"), 0.0),
            tex: tr(get(cc, "clearcoatTexture"), ""),
            roughness: fin(get(cc, "clearcoatRoughnessFactor"), 0.0),
            roughness_tex: tr(get(cc, "clearcoatRoughnessTexture"), ""),
            normal_tex: tr(get(cc, "clearcoatNormalTexture"), "scale"),
        });
    }
    let sh = get(x, "KHR_materials_sheen");
    if is_obj(sh) {
        mat.sheen = Some(Sheen {
            color: vecn(get(sh, "sheenColorFactor"), [0.0; 3]),
            color_tex: tr(get(sh, "sheenColorTexture"), ""),
            roughness: fin(get(sh, "sheenRoughnessFactor"), 0.0),
            roughness_tex: tr(get(sh, "sheenRoughnessTexture"), ""),
        });
    }
    let sp = get(x, "KHR_materials_specular");
    if is_obj(sp) {
        mat.specular = Some(Specular {
            factor: fin(get(sp, "specularFactor"), 1.0),
            tex: tr(get(sp, "specularTexture"), ""),
            color: vecn(get(sp, "specularColorFactor"), [1.0; 3]),
            color_tex: tr(get(sp, "specularColorTexture"), ""),
        });
    }
    let ir = get(x, "KHR_materials_iridescence");
    if is_obj(ir) {
        mat.iridescence = Some(Iridescence {
            factor: fin(get(ir, "iridescenceFactor"), 0.0),
            tex: tr(get(ir, "iridescenceTexture"), ""),
            ior: fin(get(ir, "iridescenceIor"), 1.3),
            thickness_min: fin(get(ir, "iridescenceThicknessMinimum"), 100.0),
            thickness_max: fin(get(ir, "iridescenceThicknessMaximum"), 400.0),
            thickness_tex: tr(get(ir, "iridescenceThicknessTexture"), ""),
        });
    }
    let an = get(x, "KHR_materials_anisotropy");
    if is_obj(an) {
        mat.anisotropy = Some(Anisotropy {
            strength: fin(get(an, "anisotropyStrength"), 0.0),
            rotation: fin(get(an, "anisotropyRotation"), 0.0),
            tex: tr(get(an, "anisotropyTexture"), ""),
        });
    }
    let di = get(x, "KHR_materials_dispersion");
    if is_obj(di) {
        mat.dispersion = cc_m3d::js::max(0.0, fin(get(di, "dispersion"), 0.0));
    }
    if is_obj(get(x, "KHR_materials_variants")) {
        notes.add("gltf.note.variants", None);
    }
    mat
}

/// `JSON.stringify([key, vars])`'s counterpart for an error, as the oracle writes it.
fn pair(key: &str, vars: &[(String, Value)]) -> String {
    let v = if vars.is_empty() {
        Value::Null
    } else {
        let mut m = Map::new();
        for (k, x) in vars {
            m.insert(k.clone(), x.clone());
        }
        Value::Object(m)
    };
    json!([key, v]).to_string()
}

impl GltfError {
    /// `[key, vars]` as compact JSON (what a test compares; the text itself depends on the language tables).
    pub fn key_json(&self) -> String {
        pair(self.key, &self.vars)
    }
}
impl Note {
    /// `[key, vars]` as compact JSON.
    pub fn key_json(&self) -> String {
        match &self.name {
            Some(n) => pair(self.key, &[("name".to_string(), Value::String(n.clone()))]),
            None => pair(self.key, &[]),
        }
    }
}

/// glTF bytes (.glb, or .gltf JSON) → [`Scene`] (`readGltf(bytes, opts)`).
pub fn read_gltf(input: &[u8], opts: &Opts) -> R<Scene> {
    let limits = opts.limits.clone().unwrap_or_default();
    let (json, bin) = parse_container(input)?;
    let mut notes = Notes(Vec::new());
    let strings = |v: Option<&Value>| -> Vec<String> { arr(v).iter().filter_map(|x| x.as_str().map(str::to_string)).collect() };
    let used = strings(get(Some(&json), "extensionsUsed"));
    let required = strings(get(Some(&json), "extensionsRequired"));
    for e in &required {
        if !SUPPORTED.contains(&e.as_str()) {
            return Err(GltfError::extension(&jstr(Some(&Value::String(e.clone())), 80)));
        }
        if e == "KHR_draco_mesh_compression" && opts.draco.is_none() {
            return Err(GltfError::extension(e));
        }
        if (e == "EXT_meshopt_compression" || e == "KHR_meshopt_compression") && opts.meshopt.is_none() {
            return Err(GltfError::extension(e));
        }
    }
    for e in &used {
        if !SUPPORTED.contains(&e.as_str()) && !METADATA.contains(&e.as_str()) {
            notes.add("gltf.note.extension", Some(jstr(Some(&Value::String(e.clone())), 80)));
        }
    }

    // ---- buffers
    let mut buffers: Vec<Cow<[u8]>> = Vec::new();
    for (i, b) in arr(get(Some(&json), "buffers")).iter().enumerate() {
        if !is_obj(Some(b)) {
            return Err(damaged(&format!("buffer {i} is not an object")));
        }
        let want = get(Some(b), "byteLength");
        let ext = get(Some(b), "extensions");
        let fallback = get(get(ext, "EXT_meshopt_compression"), "fallback") == Some(&Value::Bool(true))
            || get(get(ext, "KHR_meshopt_compression"), "fallback") == Some(&Value::Bool(true));
        let uri = get(Some(b), "uri");
        let mut data: Cow<[u8]>;
        if uri.is_none() && fallback && !(i == 0 && bin.is_some()) {
            // a meshopt fallback buffer holds nothing: every view on it is unpacked from its compressed copy below
            match int(want) {
                Some(w) if w >= 0.0 && w <= limits.accessor * 4.0 => data = Cow::Owned(vec![0u8; w as usize]),
                _ => return Err(GltfError::too_big()),
            }
        } else if uri.is_none() {
            match (i, bin) {
                (0, Some(bn)) => data = Cow::Borrowed(bn),
                _ => return Err(damaged(&format!("buffer {i} has no data"))),
            }
        } else if let Some(Value::String(u)) = uri {
            match data_uri(u)? {
                Some(d) => data = Cow::Owned(d),
                None => {
                    let Some(res) = opts.resolve else { return Err(GltfError::missing(&jstr(uri, 120))) };
                    match res(&safe_uri(u)) {
                        Some(d) => data = Cow::Owned(d),
                        None => return Err(GltfError::missing(&jstr(uri, 120))),
                    }
                }
            }
        } else {
            return Err(damaged(&format!("buffer {i} has a bad uri")));
        }
        let w = match int(want) {
            Some(w) if w >= 0.0 && data.len() as f64 >= w => w as usize,
            _ => return Err(damaged(&format!("buffer {i} is shorter than it says"))),
        };
        match &mut data {
            Cow::Borrowed(s) => *s = s.get(..w).unwrap_or(&[]),
            Cow::Owned(v) => v.truncate(w),
        }
        buffers.push(data);
    }

    // ---- buffer views (meshopt-compressed ones are unpacked here, before any accessor reads them)
    let views_in = arr(get(Some(&json), "bufferViews"));
    let mut views: Vec<View> = Vec::new();
    for (i, v) in views_in.iter().enumerate() {
        if !is_obj(Some(v)) {
            return Err(damaged(&format!("buffer view {i} is not an object")));
        }
        let bi = idx(get(Some(v), "buffer"), buffers.len());
        let off = match nullish(get(Some(v), "byteOffset")) {
            None => Some(0.0),
            Some(x) => int(Some(x)),
        };
        let len = int(get(Some(v), "byteLength"));
        let buf_len = bi.and_then(|b| buffers.get(b)).map(|b| b.len() as f64);
        let ok = match (bi, off, len, buf_len) {
            (Some(_), Some(o), Some(l), Some(bl)) => o >= 0.0 && l >= 0.0 && o + l <= bl,
            _ => false,
        };
        if !ok {
            return Err(damaged(&format!("buffer view {i} runs past its buffer")));
        }
        let stride = get(Some(v), "byteStride");
        if let Some(s) = stride {
            let good = int(Some(s)).is_some_and(|s| (4.0..=252.0).contains(&s) && s % 4.0 == 0.0);
            if !good {
                return Err(damaged(&format!("buffer view {i} has a bad stride")));
            }
        }
        let (o, l) = (off.unwrap_or(0.0) as usize, len.unwrap_or(0.0) as usize);
        views.push(View { buf: bi.unwrap_or(0), start: o, end: o + l, owned: None, stride: int(stride).unwrap_or(0.0) });
    }
    for (i, v) in views_in.iter().enumerate() {
        let ext = get(Some(v), "extensions");
        let e1 = get(ext, "EXT_meshopt_compression");
        let mx = if truthy(e1) { e1 } else { get(ext, "KHR_meshopt_compression") };
        let Some(mx) = mx.filter(|x| is_obj(Some(x))) else { continue };
        let Some(meshopt) = opts.meshopt else { return Err(GltfError::extension("EXT_meshopt_compression")) };
        let src = idx(get(Some(mx), "buffer"), buffers.len()).and_then(|b| buffers.get(b));
        let off = match nullish(get(Some(mx), "byteOffset")) {
            None => Some(0.0),
            Some(x) => int(Some(x)),
        };
        let (len, stride, count) = (int(get(Some(mx), "byteLength")), int(get(Some(mx), "byteStride")), int(get(Some(mx), "count")));
        let broken = || damaged(&format!("buffer view {i} has a broken meshopt block"));
        let (Some(src), Some(off), Some(len), Some(stride), Some(count)) = (src, off, len, stride, count) else { return Err(broken()) };
        if off < 0.0
            || off + len > src.len() as f64
            || stride < 1.0
            || stride > 256.0
            || count < 0.0
            || count * stride > limits.accessor * 4.0
        {
            return Err(broken());
        }
        let mode = match jstr_of(get(Some(mx), "mode")) {
            Some(m @ ("ATTRIBUTES" | "TRIANGLES" | "INDICES")) => Some(m),
            _ => None,
        };
        let filter = match nullish(get(Some(mx), "filter")) {
            None => Some("NONE"),
            Some(Value::String(f)) => ["NONE", "OCTAHEDRAL", "QUATERNION", "EXPONENTIAL", "COLOR"].into_iter().find(|x| x == f),
            Some(_) => None,
        };
        let (Some(mode), Some(filter)) = (mode, filter) else {
            return Err(damaged(&format!("buffer view {i} names an unknown meshopt mode")));
        };
        let mut out = vec![0u8; (count * stride) as usize];
        // src.subarray(off, off + len)
        let (b, e) = crate_subarray(src.len(), off, off + len);
        let part = src.get(b..e).unwrap_or(&[]);
        meshopt(&mut out, count as usize, stride as usize, part, mode, filter)
            .map_err(|e| damaged(&format!("a meshopt block does not unpack ({})", msg80(&e))))?;
        if let Some(view) = views.get_mut(i) {
            view.owned = Some(out);
            view.stride = int(get(Some(v), "byteStride")).unwrap_or(0.0);
        }
    }

    let acc_in = arr(get(Some(&json), "accessors"));
    let mut ctx = Ctx { buffers, views, acc_in, limits: limits.clone(), budget: limits.numbers, cache: HashMap::new() };

    // ---- images, samplers, textures
    let mut images: Vec<Option<Image>> = Vec::new();
    let mut image_bytes = 0.0f64;
    let img_in = arr(get(Some(&json), "images"));
    for (i, im) in img_in.iter().take(limits.images as usize).enumerate() {
        let mut bytes: Option<Vec<u8>> = None;
        if !is_obj(Some(im)) {
            images.push(None);
            continue;
        }
        if let Some(bv) = get(Some(im), "bufferView") {
            bytes = ctx.view_at(Some(bv)).map(|v| ctx.view_bytes(v).to_vec());
        } else if let Some(Value::String(u)) = get(Some(im), "uri") {
            bytes = data_uri(u)?;
            if bytes.is_none() {
                if let Some(res) = opts.resolve {
                    bytes = res(&safe_uri(u));
                }
            }
            if bytes.is_none() {
                notes.add("gltf.note.image_missing", None);
            }
        }
        let mime = bytes.as_deref().and_then(sniff_image);
        if bytes.is_some() && mime.is_none() {
            notes.add("gltf.note.image_kind", None);
        }
        if mime == Some("image/ktx2") {
            notes.add("gltf.note.ktx2", None);
        }
        image_bytes += bytes.as_ref().map_or(0.0, |b| b.len() as f64);
        if image_bytes > limits.image_bytes {
            return Err(GltfError::too_big());
        }
        images.push(match (bytes, mime) {
            (Some(b), Some(m)) if m != "image/ktx2" => {
                Some(Image { name: jstr_or(get(Some(im), "name"), 120, || format!("image {i}")), mime: m, bytes: b })
            }
            _ => None,
        });
    }
    let samplers: Vec<Sampler> = arr(get(Some(&json), "samplers"))
        .iter()
        .map(|s| {
            let o = is_obj(Some(s));
            let f = |k: &str| if o { nullish(get(Some(s), k)).cloned().unwrap_or(Value::Null) } else { Value::Null };
            let w = |k: &str| if o { fin(get(Some(s), k), 10497.0) } else { 10497.0 };
            Sampler { mag_filter: f("magFilter"), min_filter: f("minFilter"), wrap_s: w("wrapS"), wrap_t: w("wrapT") }
        })
        .collect();
    let mut textures: Vec<Texture> = Vec::new();
    for tx in arr(get(Some(&json), "textures")) {
        if !is_obj(Some(tx)) {
            textures.push(Texture { image: None, sampler: None });
            continue;
        }
        let ext = get(Some(tx), "extensions");
        let mut src = get(Some(tx), "source");
        let webp = get(ext, "EXT_texture_webp");
        if is_obj(webp) {
            src = get(webp, "source");
        } else if is_obj(get(ext, "KHR_texture_basisu")) && src.is_none() {
            notes.add("gltf.note.ktx2", None);
        }
        textures.push(Texture { image: idx(src, images.len()), sampler: idx(get(Some(tx), "sampler"), samplers.len()) });
    }

    // ---- materials
    let materials: Vec<Material> = arr(get(Some(&json), "materials"))
        .iter()
        .take(limits.materials as usize)
        .enumerate()
        .map(|(i, m)| read_material(Some(m), i, textures.len(), &mut notes))
        .collect();

    // ---- meshes
    let meshes_in = arr(get(Some(&json), "meshes"));
    if meshes_in.len() as f64 > limits.meshes {
        return Err(GltfError::too_big());
    }
    let mut prims = 0.0f64;
    let mut meshes: Vec<Mesh> = Vec::new();
    for (mi, m) in meshes_in.iter().enumerate() {
        if !is_obj(Some(m)) {
            meshes.push(Mesh { name: format!("Mesh {mi}"), weights: Vec::new(), primitives: Vec::new() });
            continue;
        }
        let mut out = Mesh {
            name: jstr_or(get(Some(m), "name"), 120, || format!("Mesh {mi}")),
            weights: arr(get(Some(m), "weights")).iter().map(|w| fin(Some(w), 0.0)).collect(),
            primitives: Vec::new(),
        };
        for p in arr(get(Some(m), "primitives")) {
            prims += 1.0;
            if prims > limits.primitives {
                return Err(GltfError::too_big());
            }
            if !is_obj(Some(p)) || !is_obj(get(Some(p), "attributes")) {
                return Err(damaged(&format!("mesh {mi} has a broken primitive")));
            }
            let mode = match nullish(get(Some(p), "mode")) {
                None => Some(4.0),
                Some(x) => int(Some(x)),
            };
            let Some(mode) = mode.filter(|m| (0.0..=6.0).contains(m)) else {
                return Err(damaged(&format!("mesh {mi} has an unknown primitive mode")));
            };
            let at = get(Some(p), "attributes");
            let defined = |k: &str| get(at, k).is_some();
            let dx = get(get(Some(p), "extensions"), "KHR_draco_mesh_compression");
            let mut draco_out: Option<DracoOut> = None;
            let mut is_draco = false;
            if is_obj(dx) {
                let Some(draco) = opts.draco else { return Err(GltfError::extension("KHR_draco_mesh_compression")) };
                let v = ctx.view_at(get(dx, "bufferView"));
                let dattrs = get(dx, "attributes");
                let (Some(v), true) = (v, is_obj(dattrs)) else {
                    return Err(damaged(&format!("mesh {mi} has a broken Draco block")));
                };
                let mut list: Vec<(String, i64, DracoKind)> = Vec::new();
                if let Some(Value::Object(o)) = dattrs {
                    for (k, id) in o {
                        let Some(idv) = int(Some(id)) else { continue };
                        if idv < 0.0 || !defined(k) {
                            continue;
                        }
                        list.push((k.clone(), idv as i64, if k.starts_with("JOINTS_") { DracoKind::U16 } else { DracoKind::F32 }));
                    }
                }
                draco_out =
                    Some(draco(ctx.view_bytes(v), &list).map_err(|e| damaged(&format!("a Draco block does not unpack ({})", msg80(&e))))?);
                is_draco = true;
            }
            // → (data, nc): Draco's own arrays, or the accessor's
            let attr = |ctx: &mut Ctx, k: &str, nc: usize| -> R<Option<(Rc<Data>, usize)>> {
                if !defined(k) {
                    return Ok(None);
                }
                let r: (Rc<Data>, usize) = match draco_out.as_ref().and_then(|d| d.attrs.get(k).map(|a| (d.points, a))) {
                    Some((points, a)) => {
                        if a.data.len() != points * a.nc {
                            return Err(damaged("a Draco attribute has the wrong size"));
                        }
                        (Rc::new(a.data.clone()), a.nc)
                    }
                    None => {
                        let r = ctx.accessor(get(at, k), k)?;
                        (Rc::clone(&r.data), r.nc)
                    }
                };
                if r.1 != nc && !(k.starts_with("COLOR_") && r.1 == 3) {
                    return Err(damaged(&format!("{k} has the wrong shape")));
                }
                Ok(Some(r))
            };
            let Some((pd, _)) = attr(&mut ctx, "POSITION", 3)? else {
                notes.add("gltf.note.no_positions", None);
                continue;
            };
            let pf = pd.floats();
            let count = pf.len() / 3;
            if pf.iter().any(|x| !x.is_finite() || x.abs() > 1e7) {
                return Err(damaged("a position is not a sane number"));
            }
            let fl = |ctx: &mut Ctx, k: &str, nc: usize| -> R<Option<Vec<f32>>> {
                let Some((d, rnc)) = attr(ctx, k, nc)? else { return Ok(None) };
                let f = d.floats();
                if f.len() != count * rnc {
                    return Err(damaged(&format!("{k} has a different count from POSITION")));
                }
                Ok(Some(f))
            };
            let mut prim = Primitive {
                mode: mode as u8,
                material: idx(get(Some(p), "material"), materials.len()),
                positions: pf.clone(),
                normals: None,
                tangents: None,
                uvs: Vec::new(),
                colors: Vec::new(),
                joints: Vec::new(),
                weights: Vec::new(),
                indices: None,
                count,
                targets: Vec::new(),
                draco: is_draco,
            };
            prim.normals = fl(&mut ctx, "NORMAL", 3)?;
            prim.tangents = fl(&mut ctx, "TANGENT", 4)?;
            let mut n = 0;
            while n < 8 && defined(&format!("TEXCOORD_{n}")) {
                prim.uvs.push(fl(&mut ctx, &format!("TEXCOORD_{n}"), 2)?);
                n += 1;
            }
            n = 0;
            while n < 4 && defined(&format!("COLOR_{n}")) {
                let k = format!("COLOR_{n}");
                let (d, nc) = attr(&mut ctx, &k, 4)?.ok_or_else(|| damaged("COLOR is missing"))?;
                let f = d.floats();
                if f.len() != count * nc {
                    return Err(damaged("COLOR has a different count from POSITION"));
                }
                let mut rgba = vec![0.0f32; count * 4];
                for i in 0..count {
                    for c in 0..3 {
                        if let (Some(o), Some(s)) = (rgba.get_mut(i * 4 + c), f.get(i * nc + c)) {
                            *o = *s;
                        }
                    }
                    if let Some(o) = rgba.get_mut(i * 4 + 3) {
                        *o = if nc == 4 { f.get(i * nc + 3).copied().unwrap_or(0.0) } else { 1.0 };
                    }
                }
                prim.colors.push(rgba);
                n += 1;
            }
            n = 0;
            while n < 4 && defined(&format!("JOINTS_{n}")) {
                let k = format!("JOINTS_{n}");
                let (d, _) = attr(&mut ctx, &k, 4)?.ok_or_else(|| damaged("JOINTS is missing"))?;
                if d.len() != count * 4 {
                    return Err(damaged("JOINTS has a different count from POSITION"));
                }
                prim.joints.push(d.u16s());
                let w = fl(&mut ctx, &format!("WEIGHTS_{n}"), 4)?;
                prim.weights.push(w.unwrap_or_else(|| vec![0.0; count * 4]));
                n += 1;
            }
            if let Some(d) = &draco_out {
                prim.indices = Some(d.indices.clone());
            } else if let Some(pi) = get(Some(p), "indices") {
                let r = ctx.accessor(Some(pi), "indices")?;
                if r.nc != 1 || !matches!(r.component_type, Some(5121.0 | 5123.0 | 5125.0)) {
                    return Err(damaged("indices have the wrong type"));
                }
                prim.indices = Some(r.data.u32s());
            }
            if let Some(ix) = &prim.indices {
                if ix.iter().any(|i| *i as usize >= count) {
                    return Err(damaged("an index points past the vertices"));
                }
            }
            for tg in arr(get(Some(p), "targets")) {
                if !is_obj(Some(tg)) {
                    continue;
                }
                let one = |ctx: &mut Ctx, k: &str| -> R<Option<Vec<f32>>> {
                    let Some(v) = get(Some(tg), k) else { return Ok(None) };
                    let r = ctx.accessor(Some(v), "a morph target")?;
                    if r.nc != 3 || r.count != count {
                        return Err(damaged("a morph target has the wrong size"));
                    }
                    Ok(Some(r.data.floats()))
                };
                let positions = one(&mut ctx, "POSITION")?;
                let normals = one(&mut ctx, "NORMAL")?;
                let tangents = one(&mut ctx, "TANGENT")?;
                prim.targets.push(Target { positions, normals, tangents });
            }
            out.primitives.push(prim);
        }
        meshes.push(out);
    }

    // ---- cameras, lights
    let cameras: Vec<Camera> = arr(get(Some(&json), "cameras"))
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let c = if is_obj(Some(c)) { Some(c) } else { None };
            let p = get(c, "perspective").filter(|v| is_obj(Some(v)));
            let o = get(c, "orthographic").filter(|v| is_obj(Some(v)));
            let name = jstr_or(get(c, "name"), 80, || format!("Camera {}", i + 1));
            if jstr_of(get(c, "type")) == Some("orthographic") && o.is_some() {
                return Camera::Orthographic {
                    name,
                    xmag: fin(get(o, "xmag"), 1.0),
                    ymag: fin(get(o, "ymag"), 1.0),
                    znear: fin(get(o, "znear"), 0.01),
                    zfar: fin(get(o, "zfar"), 1000.0),
                };
            }
            Camera::Perspective {
                name,
                yfov: fin(get(p, "yfov"), 0.8),
                aspect: crate::jsx::finite(get(p, "aspectRatio")),
                znear: fin(get(p, "znear"), 0.01),
                zfar: fin(get(p, "zfar"), f64::INFINITY),
            }
        })
        .collect();
    let lights: Vec<Light> = arr(get(get(get(Some(&json), "extensions"), "KHR_lights_punctual"), "lights"))
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let l = if is_obj(Some(l)) { Some(l) } else { None };
            let kind = match jstr_of(get(l, "type")) {
                Some("directional") => "directional",
                Some("spot") => "spot",
                _ => "point",
            };
            let spot = get(l, "spot");
            Light {
                name: jstr_or(get(l, "name"), 80, || format!("Light {}", i + 1)),
                kind,
                color: vecn(get(l, "color"), [1.0; 3]),
                intensity: cc_m3d::js::max(0.0, fin(get(l, "intensity"), 1.0)),
                range: fin(get(l, "range"), f64::INFINITY),
                inner: fin(get(spot, "innerConeAngle"), 0.0),
                outer: fin(get(spot, "outerConeAngle"), core::f64::consts::FRAC_PI_4),
            }
        })
        .collect();

    // ---- nodes (a tree: a node with two parents, or a loop, is refused)
    let nodes_in = arr(get(Some(&json), "nodes"));
    if nodes_in.len() as f64 > limits.nodes {
        return Err(GltfError::too_big());
    }
    let mut parent: Vec<i64> = vec![-1; nodes_in.len()];
    let mut nodes: Vec<Node> = Vec::new();
    let skins_in = arr(get(Some(&json), "skins"));
    for (i, n) in nodes_in.iter().enumerate() {
        let n = if is_obj(Some(n)) { Some(n) } else { None };
        let mut children = Vec::new();
        for c in arr(get(n, "children")) {
            let ci = idx(Some(c), nodes_in.len());
            match ci {
                Some(ci) if ci != i && parent.get(ci) == Some(&-1) => {
                    if let Some(p) = parent.get_mut(ci) {
                        *p = i as i64;
                    }
                    children.push(ci);
                }
                _ => return Err(damaged(&format!("node {i} has a child that is not its own"))),
            }
        }
        let mut instances = None;
        let gi = get(get(n, "extensions"), "EXT_mesh_gpu_instancing");
        if is_obj(gi) && is_obj(get(gi, "attributes")) {
            let a = get(gi, "attributes");
            let getk = |ctx: &mut Ctx, k: &str, nc: usize| -> R<Option<Vec<f32>>> {
                let Some(v) = get(a, k) else { return Ok(None) };
                let r = ctx.accessor(Some(v), "instancing")?;
                if r.nc != nc {
                    return Err(damaged(&format!("instancing {k} has the wrong shape")));
                }
                Ok(Some(r.data.floats()))
            };
            let tt = getk(&mut ctx, "TRANSLATION", 3)?;
            let rr = getk(&mut ctx, "ROTATION", 4)?;
            let ss = getk(&mut ctx, "SCALE", 3)?;
            let count = if let Some(t) = &tt {
                t.len() / 3
            } else if let Some(r) = &rr {
                r.len() / 4
            } else if let Some(s) = &ss {
                s.len() / 3
            } else {
                0
            };
            let mism = tt.as_ref().is_some_and(|t| t.len() != count * 3)
                || rr.as_ref().is_some_and(|r| r.len() != count * 4)
                || ss.as_ref().is_some_and(|s| s.len() != count * 3);
            if mism {
                return Err(damaged("instancing attributes differ in count"));
            }
            if count > 0 {
                instances = Some(Instances { count, t: tt, r: rr, s: ss });
            }
        }
        let light = get(get(get(n, "extensions"), "KHR_lights_punctual"), "light");
        nodes.push(Node {
            name: jstr(get(n, "name"), 120),
            matrix: node_matrix(n, i)?,
            mesh: idx(get(n, "mesh"), meshes.len()),
            camera: idx(get(n, "camera"), cameras.len()),
            light: idx(light, lights.len()),
            skin: idx(get(n, "skin"), skins_in.len()),
            children,
            weights: match get(n, "weights") {
                Some(Value::Array(w)) => Some(w.iter().map(|x| fin(Some(x), 0.0)).collect()),
                _ => None,
            },
            instances,
        });
    }
    // a loop has no root above it: walk up from each node
    for i in 0..nodes.len() {
        let mut k = i as i64;
        let mut d = 0.0;
        while parent.get(k as usize).is_some_and(|p| *p != -1) {
            k = parent.get(k as usize).copied().unwrap_or(-1);
            if d > limits.depth || k == i as i64 {
                return Err(damaged("the node tree loops or is too deep"));
            }
            d += 1.0;
        }
    }

    // ---- skins, animations
    let mut skins: Vec<Skin> = Vec::new();
    for (i, s) in skins_in.iter().enumerate() {
        let s = if is_obj(Some(s)) { Some(s) } else { None };
        let joints: Vec<usize> = arr(get(s, "joints")).iter().filter_map(|j| idx(Some(j), nodes.len())).collect();
        let mut ibm = None;
        if let Some(b) = get(s, "inverseBindMatrices") {
            let r = ctx.accessor(Some(b), "a skin")?;
            if r.ty.as_deref() != Some("MAT4") || r.count < joints.len() {
                return Err(damaged(&format!("skin {i} has too few bind matrices")));
            }
            ibm = Some(r.data.floats());
        }
        skins.push(Skin {
            name: jstr_or(get(s, "name"), 80, || format!("Skin {}", i + 1)),
            joints,
            ibm,
            skeleton: idx(get(s, "skeleton"), nodes.len()),
        });
    }
    let mut animations: Vec<Animation> = Vec::new();
    for (i, a) in arr(get(Some(&json), "animations")).iter().take(limits.animations as usize).enumerate() {
        let a = if is_obj(Some(a)) { Some(a) } else { None };
        let mut samplers: Vec<AnimSampler> = Vec::new();
        for s in arr(get(a, "samplers")) {
            if !is_obj(Some(s)) {
                return Err(damaged(&format!("animation {i} has a broken sampler")));
            }
            let inp = ctx.accessor(get(Some(s), "input"), "an animation")?;
            let outp = ctx.accessor(get(Some(s), "output"), "an animation")?;
            if inp.nc != 1 {
                return Err(damaged(&format!("animation {i} times are not scalars")));
            }
            let interpolation = match jstr_of(get(Some(s), "interpolation")) {
                Some("STEP") => "STEP",
                Some("CUBICSPLINE") => "CUBICSPLINE",
                _ => "LINEAR",
            };
            let input = inp.data.floats();
            for k in 1..input.len() {
                if !(input[k] >= input[k - 1]) {
                    return Err(damaged(&format!("animation {i} times go backwards")));
                }
            }
            samplers.push(AnimSampler { input, output: outp.data.floats(), interpolation, size: outp.nc });
        }
        let mut channels: Vec<Channel> = Vec::new();
        for c in arr(get(a, "channels")) {
            if !is_obj(Some(c)) || !is_obj(get(Some(c), "target")) {
                continue;
            }
            let target = get(Some(c), "target");
            if is_obj(get(get(target, "extensions"), "KHR_animation_pointer")) {
                notes.add("gltf.note.pointer", None);
                continue;
            }
            let path = match jstr_of(get(target, "path")) {
                Some("translation") => Some("translation"),
                Some("rotation") => Some("rotation"),
                Some("scale") => Some("scale"),
                Some("weights") => Some("weights"),
                _ => None,
            };
            let node = idx(get(target, "node"), nodes.len());
            let sampler = idx(get(Some(c), "sampler"), samplers.len());
            if let (Some(path), Some(node), Some(sampler)) = (path, node, sampler) {
                channels.push(Channel { node, path, sampler });
            }
        }
        animations.push(Animation { name: jstr_or(get(a, "name"), 80, || format!("Animation {}", i + 1)), channels, samplers });
    }

    let mut scenes: Vec<SceneRec> = arr(get(Some(&json), "scenes"))
        .iter()
        .enumerate()
        .map(|(i, s)| SceneRec {
            name: jstr_or(get(Some(s), "name"), 80, || format!("Scene {}", i + 1)),
            nodes: arr(get(Some(s), "nodes"))
                .iter()
                .filter_map(|n| idx(Some(n), nodes.len()))
                .filter(|n| parent.get(*n) == Some(&-1))
                .collect(),
        })
        .collect();
    let mut scene = idx(get(Some(&json), "scene"), scenes.len());
    if scene.is_none() && !scenes.is_empty() {
        scene = Some(0);
    }
    if scenes.is_empty() {
        // no scene: every root node (or, with no nodes, every mesh at the origin)
        let mut roots: Vec<usize> = (0..nodes.len()).filter(|i| parent.get(*i) == Some(&-1)).collect();
        if roots.is_empty() {
            for (i, m) in meshes.iter().enumerate() {
                nodes.push(Node {
                    name: m.name.clone(),
                    matrix: IDENT,
                    mesh: Some(i),
                    camera: None,
                    light: None,
                    skin: None,
                    children: Vec::new(),
                    weights: None,
                    instances: None,
                });
                roots.push(nodes.len() - 1);
            }
        }
        scenes.push(SceneRec { name: "Scene".to_string(), nodes: roots });
        scene = Some(0);
    }
    let asset = get(Some(&json), "asset");
    Ok(Scene {
        asset: Asset {
            version: slice16(&to_js_string(get(asset, "version")), 10),
            generator: jstr(get(asset, "generator"), 200),
            copyright: jstr(get(asset, "copyright"), 400),
        },
        extensions_used: used,
        extensions_required: required,
        scene,
        scenes,
        nodes,
        meshes,
        materials,
        textures,
        images,
        samplers,
        cameras,
        lights,
        skins,
        animations,
        notes: notes.0,
    })
}

/// `u8.subarray(begin, end)` with JS's relative-index rules → (start, end).
fn crate_subarray(len: usize, begin: f64, end: f64) -> (usize, usize) {
    let rel = |x: f64| -> usize {
        let x = if x.is_nan() { 0.0 } else { x.trunc() };
        let l = len as f64;
        let v = if x < 0.0 { (l + x).max(0.0) } else { x.min(l) };
        crate::num::index(v).unwrap_or(0)
    };
    let a = rel(begin);
    (a, rel(end).max(a))
}

// ---------------------------------------------------------------------------------------------------- JSON shape

fn n(x: f64) -> Value {
    if x.is_finite() { serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number) } else { Value::Null }
}
fn ns(xs: &[f64]) -> Value {
    Value::Array(xs.iter().map(|x| n(*x)).collect())
}
fn fs(xs: &[f32]) -> Value {
    Value::Array(xs.iter().map(|x| n(f64::from(*x))).collect())
}
fn opt_fs(xs: &Option<Vec<f32>>) -> Value {
    xs.as_ref().map_or(Value::Null, |v| fs(v))
}
fn opt_i(x: Option<usize>) -> Value {
    x.map_or(Value::Null, |v| json!(v))
}
fn tex(t: &Option<TexRef>) -> Value {
    match t {
        None => Value::Null,
        Some(t) => {
            let mut m = Map::new();
            m.insert("texture".into(), json!(t.texture));
            m.insert("texCoord".into(), json!(t.tex_coord));
            m.insert(
                "transform".into(),
                t.transform
                    .as_ref()
                    .map_or(Value::Null, |x| json!({ "offset": ns(&x.offset), "rotation": n(x.rotation), "scale": ns(&x.scale) })),
            );
            if let Some(s) = t.scale {
                m.insert("scale".into(), n(s));
            }
            if let Some(s) = t.strength {
                m.insert("strength".into(), n(s));
            }
            Value::Object(m)
        }
    }
}

impl Material {
    fn to_json(&self) -> Value {
        json!({
            "name": self.name, "baseColor": ns(&self.base_color), "baseColorTex": tex(&self.base_color_tex),
            "metallic": n(self.metallic), "roughness": n(self.roughness), "metallicRoughnessTex": tex(&self.metallic_roughness_tex),
            "normalTex": tex(&self.normal_tex), "occlusionTex": tex(&self.occlusion_tex), "emissive": ns(&self.emissive),
            "emissiveTex": tex(&self.emissive_tex), "emissiveStrength": n(self.emissive_strength), "alphaMode": self.alpha_mode,
            "alphaCutoff": n(self.alpha_cutoff), "doubleSided": self.double_sided, "unlit": self.unlit, "ior": n(self.ior),
            "transmission": n(self.transmission), "transmissionTex": tex(&self.transmission_tex),
            "volume": self.volume.as_ref().map_or(Value::Null, |v| json!({ "thickness": n(v.thickness), "thicknessTex": tex(&v.thickness_tex),
                "attenuationDistance": n(v.attenuation_distance), "attenuationColor": ns(&v.attenuation_color) })),
            "clearcoat": self.clearcoat.as_ref().map_or(Value::Null, |c| json!({ "factor": n(c.factor), "tex": tex(&c.tex), "roughness": n(c.roughness),
                "roughnessTex": tex(&c.roughness_tex), "normalTex": tex(&c.normal_tex) })),
            "sheen": self.sheen.as_ref().map_or(Value::Null, |s| json!({ "color": ns(&s.color), "colorTex": tex(&s.color_tex), "roughness": n(s.roughness),
                "roughnessTex": tex(&s.roughness_tex) })),
            "specular": self.specular.as_ref().map_or(Value::Null, |s| json!({ "factor": n(s.factor), "tex": tex(&s.tex), "color": ns(&s.color), "colorTex": tex(&s.color_tex) })),
            "iridescence": self.iridescence.as_ref().map_or(Value::Null, |s| json!({ "factor": n(s.factor), "tex": tex(&s.tex), "ior": n(s.ior),
                "thicknessMin": n(s.thickness_min), "thicknessMax": n(s.thickness_max), "thicknessTex": tex(&s.thickness_tex) })),
            "anisotropy": self.anisotropy.as_ref().map_or(Value::Null, |s| json!({ "strength": n(s.strength), "rotation": n(s.rotation), "tex": tex(&s.tex) })),
            "dispersion": n(self.dispersion),
        })
    }
}

impl Scene {
    /// The scene as the JS object `JSON.stringify` writes (typed arrays as arrays; Infinity and NaN as null).
    pub fn to_json(&self) -> Value {
        let prim = |p: &Primitive| -> Value {
            json!({
                "mode": p.mode, "material": opt_i(p.material), "positions": fs(&p.positions), "normals": opt_fs(&p.normals), "tangents": opt_fs(&p.tangents),
                "uvs": Value::Array(p.uvs.iter().map(opt_fs).collect()), "colors": Value::Array(p.colors.iter().map(|c| fs(c)).collect()),
                "joints": Value::Array(p.joints.iter().map(|j| json!(j)).collect()), "weights": Value::Array(p.weights.iter().map(|w| fs(w)).collect()),
                "indices": p.indices.as_ref().map_or(Value::Null, |i| json!(i)), "count": p.count,
                "targets": Value::Array(p.targets.iter().map(|t| json!({ "positions": opt_fs(&t.positions), "normals": opt_fs(&t.normals), "tangents": opt_fs(&t.tangents) })).collect()),
                "draco": p.draco,
            })
        };
        json!({
            "asset": { "version": self.asset.version, "generator": self.asset.generator, "copyright": self.asset.copyright },
            "extensionsUsed": self.extensions_used, "extensionsRequired": self.extensions_required, "scene": opt_i(self.scene),
            "scenes": Value::Array(self.scenes.iter().map(|s| json!({ "name": s.name, "nodes": s.nodes })).collect()),
            "nodes": Value::Array(self.nodes.iter().map(|x| json!({
                "name": x.name, "matrix": ns(&x.matrix), "mesh": opt_i(x.mesh), "camera": opt_i(x.camera), "light": opt_i(x.light), "skin": opt_i(x.skin),
                "children": x.children, "weights": x.weights.as_ref().map_or(Value::Null, |w| ns(w)),
                "instances": x.instances.as_ref().map_or(Value::Null, |i| json!({ "count": i.count, "t": opt_fs(&i.t), "r": opt_fs(&i.r), "s": opt_fs(&i.s) })),
            })).collect()),
            "meshes": Value::Array(self.meshes.iter().map(|m| json!({ "name": m.name, "weights": ns(&m.weights), "primitives": Value::Array(m.primitives.iter().map(prim).collect()) })).collect()),
            "materials": Value::Array(self.materials.iter().map(Material::to_json).collect()),
            "textures": Value::Array(self.textures.iter().map(|x| json!({ "image": opt_i(x.image), "sampler": opt_i(x.sampler) })).collect()),
            "images": Value::Array(self.images.iter().map(|i| i.as_ref().map_or(Value::Null, |i| json!({ "name": i.name, "mime": i.mime, "bytes": i.bytes }))).collect()),
            "samplers": Value::Array(self.samplers.iter().map(|s| json!({ "magFilter": s.mag_filter, "minFilter": s.min_filter, "wrapS": n(s.wrap_s), "wrapT": n(s.wrap_t) })).collect()),
            "cameras": Value::Array(self.cameras.iter().map(|c| match c {
                Camera::Orthographic { name, xmag, ymag, znear, zfar } => json!({ "name": name, "type": "orthographic", "xmag": n(*xmag), "ymag": n(*ymag), "znear": n(*znear), "zfar": n(*zfar) }),
                Camera::Perspective { name, yfov, aspect, znear, zfar } => json!({ "name": name, "type": "perspective", "yfov": n(*yfov), "aspect": aspect.map_or(Value::Null, n), "znear": n(*znear), "zfar": n(*zfar) }),
            }).collect()),
            "lights": Value::Array(self.lights.iter().map(|l| json!({ "name": l.name, "type": l.kind, "color": ns(&l.color), "intensity": n(l.intensity), "range": n(l.range), "inner": n(l.inner), "outer": n(l.outer) })).collect()),
            "skins": Value::Array(self.skins.iter().map(|s| json!({ "name": s.name, "joints": s.joints, "ibm": opt_fs(&s.ibm), "skeleton": opt_i(s.skeleton) })).collect()),
            "animations": Value::Array(self.animations.iter().map(|a| json!({ "name": a.name,
                "channels": Value::Array(a.channels.iter().map(|c| json!({ "node": c.node, "path": c.path, "sampler": c.sampler })).collect()),
                "samplers": Value::Array(a.samplers.iter().map(|s| json!({ "input": fs(&s.input), "output": fs(&s.output), "interpolation": s.interpolation, "size": s.size })).collect()) })).collect()),
            "notes": Value::Object(self.notes.iter().map(|x| (x.key_json(), json!(x.n))).collect()),
        })
    }
}
