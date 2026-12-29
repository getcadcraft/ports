//! cs-lib-io.js (0.17.0) — CraftScript file builtins, the parts that are plain logic: the vendored-library table and its URL
//! resolution, file names, the in-memory file host, `writeBytes`, the model a mesh becomes, and the CSV and binary-STL writers.
//! Reading real files, loading h5wasm / manifold / wasmoon and the Node file host are the page's and the CLI's (`ui`).

use crate::i18n::{F, t};
use crate::js;
use serde_json::Value;
use std::collections::BTreeMap;

pub const MAX_FILE: usize = 512 * 1024 * 1024;
pub const MAX_TRIS: f64 = 20e6;

/// The vendored libraries, key → path (paths are written with the version of the day).
pub const VENDOR: [(&str, &str); 8] = [
    ("h5wasm", "/assets/vendor/h5wasm/0.10.3/hdf5_hl.js"),
    ("manifold", "/assets/vendor/manifold-3d/3.5.4/manifold.js"),
    ("typescript", "/assets/vendor/typescript/5.9.3/typescript.mjs"),
    ("typescriptLib", "/assets/vendor/typescript/5.9.3/lib.script.d.ts"),
    ("wasmoonJs", "/assets/vendor/wasmoon/1.16.0/index.js"),
    ("wasmoonWasm", "/assets/vendor/wasmoon/1.16.0/glue.wasm"),
    ("cpythonWasm", "/assets/vendor/cpython-wasi/3.14.7/python.wasm"),
    ("cpythonStdlib", "/assets/vendor/cpython-wasi/3.14.7/python-stdlib.zip"),
];

/// `{ url, path }` of a vendored library.
#[derive(Debug, Clone, PartialEq)]
pub struct VendorPath {
    pub url: String,
    pub path: String,
}

/// The overrides the page (or worker) handed over with `setVendorUrls`.
#[derive(Debug, Default, Clone)]
pub struct VendorUrls {
    over: BTreeMap<String, String>,
}

impl VendorUrls {
    /// `setVendorUrls(urls)`: only known keys with a string value count.
    pub fn set(&mut self, urls: &Value) {
        for (k, _) in VENDOR {
            if let Some(s) = urls.get(k).and_then(Value::as_str) {
                self.over.insert(k.to_string(), s.to_string());
            }
        }
    }

    /// `vendorUrl(key)` for a module at `base` (its `import.meta.url`); `origin` is the page's origin for a blob: or data: base
    /// (empty when it has none). None for a key that is not in the table (the JS would throw on `new URL('../../../..undefined')`
    /// — it does not: it builds a URL ending in "undefined"; that spelling is returned here).
    pub fn vendor_url(&self, key: &str, base: &str, origin: &str) -> VendorPath {
        if let Some(o) = self.over.get(key).filter(|s| !s.is_empty()) {
            return VendorPath { url: o.clone(), path: o.clone() };
        }
        let p = VENDOR.iter().find(|(k, _)| *k == key).map_or("undefined", |(_, p)| *p);
        if base.starts_with("blob:") || base.starts_with("data:") {
            let u = format!("{origin}{p}");
            return VendorPath { url: u.clone(), path: u };
        }
        let u = resolve_up(base, &format!("../../../..{p}"));
        if let Some(rest) = u.strip_prefix("file://") {
            return VendorPath { url: u.clone(), path: percent_decode(rest) };
        }
        VendorPath { url: u.clone(), path: u }
    }
}

/// `new URL(rel, base)` for a base with a hierarchical path and a relative path of `../` steps then a plain tail.
fn resolve_up(base: &str, rel: &str) -> String {
    let (scheme, rest) = base.split_once("://").map_or(("", base), |(s, r)| (s, r));
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (host, path) = match rest.find('/') {
        Some(i) => (rest.get(..i).unwrap_or(""), rest.get(i..).unwrap_or("")),
        None => (rest, "/"),
    };
    let mut dirs: Vec<&str> = path.split('/').skip(1).collect();
    dirs.pop(); // the file name
    let mut tail = rel;
    while let Some(r) = tail.strip_prefix("../") {
        dirs.pop();
        tail = r;
    }
    let mut out = format!("{scheme}://{host}");
    for d in dirs {
        out.push('/');
        out.push_str(d);
    }
    out.push('/');
    out.push_str(tail.trim_start_matches('/'));
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        if c == b'%'
            && let (Some(h), Some(l)) =
                (b.get(i + 1).and_then(|x| (*x as char).to_digit(16)), b.get(i + 2).and_then(|x| (*x as char).to_digit(16)))
        {
            out.push(u8::try_from(h * 16 + l).unwrap_or(0));
            i += 3;
            continue;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `cleanName(name)`: a file name as the scripts may use it (None = not a string).
pub fn clean_name(name: Option<&str>) -> Result<String, String> {
    let name = name.filter(|n| !js::trim(n).is_empty()).ok_or_else(|| t("script.io.name_needed", &[]))?;
    if js::len16(name) > 255 || name.contains('\0') {
        return Err(t("script.io.name_bad", &[]));
    }
    Ok(js::trim(name).to_string())
}

/// The in-memory file store of the script worker (`memoryFs`): the files the page handed over, and the ones scripts saved.
#[derive(Debug, Default, Clone)]
pub struct MemoryFs {
    /// name → bytes, in insertion order
    pub files: Vec<(String, Vec<u8>)>,
    /// the files saved by scripts since the page last looked: (name, bytes, mime)
    pub written: Vec<(String, Vec<u8>, Option<String>)>,
}

impl MemoryFs {
    fn set(&mut self, name: String, bytes: Vec<u8>) {
        match self.files.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = bytes,
            None => self.files.push((name, bytes)),
        }
    }
    /// `put(name, bytes)`
    pub fn put(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let n = clean_name(Some(name))?;
        self.set(n, bytes.to_vec());
        Ok(())
    }
    /// `readFile(name)` → None when there is no such file.
    pub fn read_file(&self, name: &str) -> Result<Option<&[u8]>, String> {
        let n = clean_name(Some(name))?;
        Ok(self.files.iter().find(|(k, _)| *k == n).map(|(_, b)| b.as_slice()))
    }
    /// `writeFile(name, bytes, mime)`: stored, and handed to `onWrite` (kept in `written`).
    pub fn write_file(&mut self, name: &str, bytes: &[u8], mime: Option<&str>) -> Result<(), String> {
        let n = clean_name(Some(name))?;
        self.set(n.clone(), bytes.to_vec());
        self.written.push((n, bytes.to_vec(), mime.map(str::to_string)));
        Ok(())
    }
    /// `listFiles()`
    pub fn list_files(&self) -> Vec<String> {
        self.files.iter().map(|(n, _)| n.clone()).collect()
    }
}

/// `writeBytes(name, bytes, mime)` with a host that may or may not exist or write: the refusal in words, else the store is written.
pub fn write_bytes(host: Option<&mut MemoryFs>, name: &str, bytes: &[u8], mime: Option<&str>) -> Result<(), String> {
    let Some(h) = host else { return Err(t("script.io.no_save", &[])) };
    h.write_file(name, bytes, mime)
}

/// The model value a triangle mesh becomes (`modelFromMesh`): its nodes, elements and optional face numbers and faces.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub source: String,
    pub ref_: String,
    pub nodes: Vec<f64>,
    pub elems: Vec<i32>,
    pub tri_face: Option<Vec<i32>>,
    pub faces: Option<Value>,
}

/// `ToInt32` of a number, as `Int32Array.from` does.
pub fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = js::trunc(x).rem_euclid(4_294_967_296.0);
    let m = if m >= 2_147_483_648.0 { m - 4_294_967_296.0 } else { m };
    // `m` is an integer in the i32 range here
    m as i32
}

/// `modelFromMesh(m, { source, ref, faces })`. `tri_face` is used only when it has one number per triangle.
pub fn model_from_mesh(
    positions: &[f64],
    indices: &[f64],
    tri_face: Option<&[f64]>,
    source: &str,
    reference: &str,
    faces: Option<&Value>,
) -> Result<Model, String> {
    let elems: Vec<i32> = indices.iter().map(|x| to_int32(*x)).collect();
    #[allow(clippy::cast_precision_loss)]
    let nn = positions.len() as f64 / 3.0;
    for i in &elems {
        let i = f64::from(*i);
        if !(i >= 0.0 && i < nn) {
            return Err(t("script.io.mesh_vertex", &[]));
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let tris = elems.len() as f64 / 3.0;
    let tri_face = tri_face.filter(|f| f.len() as f64 == tris).map(|f| f.iter().map(|x| to_int32(*x)).collect());
    let faces = faces.filter(|f| f.is_array()).cloned();
    Ok(Model { source: source.to_string(), ref_: js::slice16(reference, 255), nodes: positions.to_vec(), elems, tri_face, faces })
}

/// A triangle mesh (`kind: 'tri'`): nodes x,y,z… and corner indices.
#[derive(Debug, Clone, PartialEq)]
pub struct TriMesh {
    pub nodes: Vec<f64>,
    pub elems: Vec<i32>,
}

/// `writeStl(v, name)`: binary STL of the mesh; the facet normal is the unit cross product (1 for a degenerate facet).
pub fn write_stl(m: &TriMesh, name: &str) -> Result<Vec<u8>, String> {
    let nt = m.elems.len() / 3;
    let mut out = vec![0u8; 84 + 50 * nt];
    let head = js::slice16(&format!("CraftScript {name}"), 80);
    let hb = head.as_bytes();
    if hb.len() > out.len() {
        return Err("offset is out of bounds".to_string());
    }
    if let Some(dst) = out.get_mut(..hb.len()) {
        dst.copy_from_slice(hb);
    }
    if let Some(dst) = out.get_mut(80..84) {
        dst.copy_from_slice(&u32::try_from(nt).unwrap_or(u32::MAX).to_le_bytes());
    }
    let at = |i: i32, k: usize| -> f64 { usize::try_from(i).ok().and_then(|i| m.nodes.get(3 * i + k)).copied().unwrap_or(f64::NAN) };
    for (t, tri) in m.elems.chunks_exact(3).enumerate() {
        let (a, b, c) = (tri.first().copied().unwrap_or(0), tri.get(1).copied().unwrap_or(0), tri.get(2).copied().unwrap_or(0));
        let p = |i: i32| [at(i, 0), at(i, 1), at(i, 2)];
        let (pa, pb, pc) = (p(a), p(b), p(c));
        let u = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let v = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let (mut nx, mut ny, mut nz) = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]);
        let l = js::hypot3(nx, ny, nz);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        nx /= l;
        ny /= l;
        nz /= l;
        let vals = [nx, ny, nz, pa[0], pa[1], pa[2], pb[0], pb[1], pb[2], pc[0], pc[1], pc[2]];
        let o = 84 + 50 * t;
        for (k, x) in vals.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let f = *x as f32;
            if let Some(dst) = out.get_mut(o + 4 * k..o + 4 * k + 4) {
                dst.copy_from_slice(&f.to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// `writeCsv(v, headers)` for a tensor of `n` rows and `m` columns held column-major. `headers` are the cell's texts.
pub fn write_csv(data: &[f64], n: usize, m: usize, headers: &[String]) -> Vec<u8> {
    let q = |s: &str| -> String {
        let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
        if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let mut lines: Vec<String> = Vec::new();
    if !headers.is_empty() {
        lines.push(headers.iter().map(|h| q(h)).collect::<Vec<_>>().join(","));
    }
    for i in 0..n {
        let mut r: Vec<String> = Vec::with_capacity(m);
        for j in 0..m {
            let x = data.get(i + j * n).copied().unwrap_or(f64::NAN);
            r.push(if x.is_nan() {
                "NaN".to_string()
            } else if x == f64::INFINITY {
                "Inf".to_string()
            } else if x == f64::NEG_INFINITY {
                "-Inf".to_string()
            } else {
                js::num_str(x)
            });
        }
        lines.push(r.join(","));
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s.into_bytes()
}

/// `struct(fields)`: the script value of a struct.
pub fn struct_value(fields: Value) -> Value {
    crate::jv::obj(vec![("t", "struct".into()), ("fields", fields)])
}
/// How the names of a missing file are listed (`readBytes`'s message): up to 12 names, or "none".
pub fn no_file_text(name: &str, files: Option<&[String]>) -> String {
    match files {
        Some(f) => {
            let list = f.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
            let list = if list.is_empty() { t("script.io.files_none", &[]) } else { list };
            t("script.io.no_file_list", &[("name", F::from(name)), ("files", F::S(list))])
        }
        None => t("script.io.no_file", &[("name", F::from(name))]),
    }
}
