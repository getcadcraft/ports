//! export-review.js — MW.329 "Review before download": the maths, no DOM. `read_glb_mesh` reads what glb-bim.js writes
//! (triangle meshes, node matrices, base colours linear → sRGB); `batch_preview` draws the same shape from the batches the
//! writers read; `category_counts` / `top_rows` / `class_words` feed the list. (`leftOut`, `thin`, `sha256Hex` and the
//! review flow are not here: see the ledger.)

use serde_json::Value as J;

use crate::js::{locale_cmp_plain as locale_cmp, max as jmax, min as jmin};

/// `toSrgb(c)`: linear → sRGB, clamped to 0..1.
pub fn to_srgb(c: f64) -> f64 {
    let v = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    jmin(1.0, jmax(0.0, v))
}

/// `classWords(cls)`: IfcFurnishingElement → "Furnishing element".
pub fn class_words(cls: &str) -> String {
    let s = cls.strip_prefix("Ifc").unwrap_or(cls);
    let mut w = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if let Some(p) = prev
            && (p.is_ascii_lowercase() || p.is_ascii_digit())
            && c.is_ascii_uppercase()
        {
            w.push(' ');
        }
        w.push(c);
        prev = Some(c);
    }
    let lower = w.to_lowercase();
    let mut it = lower.chars();
    match it.next() {
        Some(f) => f.to_uppercase().chain(it).collect(),
        None => String::new(),
    }
}

/// `topRows(map, n)`: the top `n` by count (ties by name), and how many are left over. Spec gap: the tie order is the numeric
/// collation (`js::locale_cmp_plain`), which parts from `localeCompare` only on names with digit runs (IFC class names have none that matter).
pub fn top_rows(counts: &[(String, f64)], n: usize) -> (Vec<(String, f64)>, usize) {
    let mut all: Vec<(String, f64)> = counts.to_vec();
    all.sort_by(|a, b| {
        let d = b.1 - a.1;
        if d != 0.0 && !d.is_nan() {
            if d < 0.0 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater }
        } else {
            locale_cmp(&a.0, &b.0)
        }
    });
    let more = all.len() - all.len().min(n);
    all.truncate(n);
    (all, more)
}

/// A shown model as `elementsOf` reads it.
#[derive(Clone, Debug, Default)]
pub struct ModelIn {
    pub visible: bool,
    pub mi: f64,
    pub key_base: f64,
    /// `classOf`: id → class (ids in order)
    pub class_of: Vec<(f64, String)>,
    pub batches: Vec<BatchIn>,
}

/// A batch: positions, indices, colour and the element runs.
#[derive(Clone, Debug, Default)]
pub struct BatchIn {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    pub color: Vec<f64>,
    pub ids: Vec<f64>,
    pub t0: Vec<u32>,
    pub tn: Vec<u32>,
}

struct Run {
    bt: usize,
    t0: u32,
    tn: u32,
}

/// The shown models' elements, `runs` in the order the keys were first met.
fn runs_of(m: &ModelIn) -> Vec<(f64, Vec<Run>)> {
    let mut runs: Vec<(f64, Vec<Run>)> = Vec::new();
    for (b, bt) in m.batches.iter().enumerate() {
        for (k, key) in bt.ids.iter().enumerate() {
            let r = Run { bt: b, t0: bt.t0.get(k).copied().unwrap_or(0), tn: bt.tn.get(k).copied().unwrap_or(0) };
            match runs.iter_mut().find(|x| x.0 == *key) {
                Some(x) => x.1.push(r),
                None => runs.push((*key, vec![r])),
            }
        }
    }
    runs
}

fn class_for(m: &ModelIn, key: f64) -> String {
    let id = key - m.key_base;
    m.class_of.iter().find(|x| x.0 == id).map_or_else(|| "IfcBuildingElementProxy".to_string(), |x| x.1.clone())
}

/// `categoryCounts(models, { isOut, spaces })`: class → elements the file carries (first-seen order).
pub fn category_counts(models: &[ModelIn], is_out: &dyn Fn(f64, &str) -> bool, spaces: bool) -> Vec<(String, f64)> {
    let mut n: Vec<(String, f64)> = Vec::new();
    for m in models.iter().filter(|m| m.visible) {
        for (key, _) in runs_of(m) {
            let cls = class_for(m, key);
            if cls == "IfcSpace" && !spaces {
                continue;
            }
            if is_out(key, &cls) {
                continue;
            }
            match n.iter_mut().find(|x| x.0 == cls) {
                Some(x) => x.1 += 1.0,
                None => n.push((cls, 1.0)),
            }
        }
    }
    n
}

/// The preview shape: `{ triangles, bounds, tris (9 per triangle), colors (3 per triangle) }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub triangles: usize,
    pub bounds: Option<([f64; 3], [f64; 3])>,
    pub tris: Vec<f32>,
    pub colors: Vec<f32>,
}

const ID4: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn at(a: &[f64], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}

fn place(p: &[f64; 16], x: f64, y: f64, z: f64) -> [f64; 3] {
    [
        at(p, 0) * x + at(p, 4) * y + at(p, 8) * z + at(p, 12),
        at(p, 1) * x + at(p, 5) * y + at(p, 9) * z + at(p, 13),
        at(p, 2) * x + at(p, 6) * y + at(p, 10) * z + at(p, 14),
    ]
}

fn grow(lo: &mut [f64; 3], hi: &mut [f64; 3], p: &[f64; 3]) {
    for k in 0..3 {
        if let (Some(l), Some(h), Some(v)) = (lo.get_mut(k), hi.get_mut(k), p.get(k)) {
            if *v < *l {
                *l = *v;
            }
            if *v > *h {
                *h = *v;
            }
        }
    }
}

/// `batchPreview(models, { matrixOf, isOut, spaces })`.
pub fn batch_preview(
    models: &[ModelIn],
    matrix_of: &dyn Fn(f64) -> Option<[f64; 16]>,
    is_out: &dyn Fn(f64, &str) -> bool,
    spaces: bool,
) -> Preview {
    let mut out: Vec<f32> = Vec::new();
    let mut col: Vec<f32> = Vec::new();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for m in models.iter().filter(|m| m.visible) {
        let p = matrix_of(m.mi).unwrap_or(ID4);
        for (key, parts) in runs_of(m) {
            let cls = class_for(m, key);
            if (cls == "IfcSpace" && !spaces) || is_out(key, &cls) {
                continue;
            }
            for r in &parts {
                let Some(bt) = m.batches.get(r.bt) else { continue };
                let rgb: [f32; 3] = [0, 1, 2].map(|k| {
                    let v = bt.color.get(k).copied().filter(|v| !v.is_nan()).unwrap_or(0.8);
                    jmin(1.0, jmax(0.0, v)) as f32
                });
                for t in 0..r.tn {
                    for c in 0..3u32 {
                        let ix = (r.t0 + t) * 3 + c;
                        let s = bt.indices.get(ix as usize).map_or(f64::NAN, |v| f64::from(*v)) * 3.0;
                        let g = |o: f64| -> f64 {
                            let i = s + o;
                            if i.is_nan() || i < 0.0 { f64::NAN } else { bt.positions.get(i as usize).map_or(f64::NAN, |v| f64::from(*v)) }
                        };
                        let q = place(&p, g(0.0), g(1.0), g(2.0));
                        out.extend(q.iter().map(|v| *v as f32));
                        grow(&mut lo, &mut hi, &q);
                    }
                    col.extend(rgb);
                }
            }
        }
    }
    let triangles = out.len() / 9;
    Preview { triangles, bounds: if triangles > 0 { Some((lo, hi)) } else { None }, tris: out, colors: col }
}

/// What `readGlbMesh` returns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlbMesh {
    pub triangles: usize,
    pub objects: usize,
    pub meshes: usize,
    pub materials: usize,
    pub pictures: usize,
    pub preview: Preview,
}

fn u32le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?))
}

fn chunks(bytes: &[u8]) -> Option<(J, Option<&[u8]>)> {
    if bytes.len() < 20 || u32le(bytes, 0)? != 0x4654_6c67 {
        return None;
    }
    let mut off = 12usize;
    let (mut json, mut bin): (Option<J>, Option<&[u8]>) = (None, None);
    while off.checked_add(8)? <= bytes.len() {
        let n = u32le(bytes, off)? as usize;
        let ty = u32le(bytes, off + 4)?;
        let body = bytes.get(off + 8..off + 8 + n)?;
        if ty == 0x4e4f_534a {
            // JSON.parse throws on bad text: no mesh
            json = Some(serde_json::from_slice(body).ok()?);
        } else if ty == 0x004e_4942 && bin.is_none() {
            bin = Some(body);
        }
        off = (off + 8 + n + 3) & !3;
    }
    json.map(|j| (j, bin))
}

fn jf(v: Option<&J>) -> Option<f64> {
    v.and_then(J::as_f64)
}

/// An accessor's numbers as f64 (None for a component type the JavaScript throws on, or bytes out of range).
fn read_accessor(j: &J, bin: &[u8], index: usize) -> Option<Vec<f64>> {
    let a = j.get("accessors")?.get(index)?;
    let v = j.get("bufferViews")?.get(a.get("bufferView")?.as_u64()? as usize)?;
    let n = match a.get("type")?.as_str()? {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        _ => return None,
    };
    let at = (jf(v.get("byteOffset")).unwrap_or(0.0) + jf(a.get("byteOffset")).unwrap_or(0.0)) as usize;
    let count = a.get("count")?.as_u64()? as usize * n;
    let w = match a.get("componentType")?.as_u64()? {
        5126 | 5125 => 4,
        5123 => 2,
        _ => return None,
    };
    let body = bin.get(at..at.checked_add(count.checked_mul(w)?)?)?;
    let ct = a.get("componentType")?.as_u64()?;
    Some(
        body.chunks(w)
            .map(|c| match ct {
                5126 => f64::from(f32::from_le_bytes(c.try_into().unwrap_or([0; 4]))),
                5125 => f64::from(u32::from_le_bytes(c.try_into().unwrap_or([0; 4]))),
                _ => f64::from(u16::from_le_bytes(c.try_into().unwrap_or([0; 2]))),
            })
            .collect(),
    )
}

fn mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut r = [0.0f64; 16];
    for i in 0..4 {
        for j in 0..4 {
            for k in 0..4 {
                if let Some(x) = r.get_mut(j * 4 + i) {
                    *x += at(a, k * 4 + i) * at(b, j * 4 + k);
                }
            }
        }
    }
    r
}

fn mat16(v: &J) -> Option<[f64; 16]> {
    let a = v.as_array()?;
    let mut m = [f64::NAN; 16];
    for (i, x) in m.iter_mut().enumerate() {
        *x = a.get(i).and_then(J::as_f64).unwrap_or(f64::NAN);
    }
    Some(m)
}

struct Walk<'a> {
    j: &'a J,
    bin: &'a [u8],
    out: Vec<f32>,
    col: Vec<f32>,
    objects: usize,
    lo: [f64; 3],
    hi: [f64; 3],
}

impl Walk<'_> {
    fn walk(&mut self, ni: usize, parent: &[f64; 16], depth: usize) -> Option<()> {
        if depth > 64 {
            return None;
        }
        let n = self.j.get("nodes")?.get(ni)?;
        let m = if let Some(mm) = n.get("matrix").filter(|v| !v.is_null()).and_then(mat16) {
            mul(parent, &mm)
        } else if let Some(t) = n.get("translation").and_then(J::as_array) {
            let g = |i: usize| t.get(i).and_then(J::as_f64).unwrap_or(f64::NAN);
            mul(parent, &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, g(0), g(1), g(2), 1.0])
        } else {
            *parent
        };
        let mesh = n.get("mesh").and_then(J::as_u64).and_then(|i| self.j.get("meshes")?.get(i as usize));
        if let Some(mesh) = mesh {
            self.objects += 1;
            for p in mesh.get("primitives")?.as_array()? {
                if p.get("mode").and_then(J::as_u64).unwrap_or(4) != 4 {
                    continue;
                }
                let Some(pi) = p.get("attributes")?.get("POSITION").and_then(J::as_u64) else { continue };
                let pos = read_accessor(self.j, self.bin, pi as usize)?;
                let idx = match p.get("indices").and_then(J::as_u64) {
                    Some(i) => Some(read_accessor(self.j, self.bin, i as usize)?),
                    None => None,
                };
                let mat = p.get("material").and_then(J::as_u64).and_then(|i| self.j.get("materials")?.get(i as usize));
                let f = mat.and_then(|m| m.get("pbrMetallicRoughness")?.get("baseColorFactor")?.as_array());
                let rgb: [f32; 3] = match f {
                    Some(f) => [0, 1, 2].map(|k| to_srgb(f.get(k).and_then(J::as_f64).unwrap_or(f64::NAN)) as f32),
                    None => [0.8, 0.8, 0.8],
                };
                let cnt = idx.as_ref().map_or(pos.len() / 3, Vec::len);
                let mut t = 0;
                while t + 2 < cnt {
                    for k in 0..3 {
                        let v = idx.as_ref().map_or((t + k) as f64, |i| i.get(t + k).copied().unwrap_or(f64::NAN));
                        let g = |o: usize| pos.get((v * 3.0) as usize + o).copied().unwrap_or(f64::NAN);
                        let q = place(&m, g(0), g(1), g(2));
                        self.out.extend(q.iter().map(|x| *x as f32));
                        grow(&mut self.lo, &mut self.hi, &q);
                    }
                    self.col.extend(rgb);
                    t += 3;
                }
            }
        }
        if let Some(ch) = n.get("children").and_then(J::as_array) {
            for c in ch {
                self.walk(c.as_u64()? as usize, &m, depth + 1)?;
            }
        }
        Some(())
    }
}

/// `readGlbMesh(bytes)`: None where the JavaScript gives null (and where it would throw on a broken file).
pub fn read_glb_mesh(bytes: &[u8]) -> Option<GlbMesh> {
    let (j, bin) = chunks(bytes)?;
    let scene = j.get("scene").and_then(J::as_u64).unwrap_or(0) as usize;
    let roots: Vec<J> =
        j.get("scenes").and_then(|s| s.get(scene)).and_then(|s| s.get("nodes")).and_then(J::as_array).cloned().unwrap_or_default();
    let mut w = Walk {
        j: &j,
        bin: bin.unwrap_or(&[]),
        out: Vec::new(),
        col: Vec::new(),
        objects: 0,
        lo: [f64::INFINITY; 3],
        hi: [f64::NEG_INFINITY; 3],
    };
    // no BIN chunk: the JavaScript's `bin` is null and no mesh is read
    let has_bin = bin.is_some();
    for r in &roots {
        if has_bin {
            w.walk(r.as_u64()? as usize, &ID4, 0)?;
        }
    }
    let len = |k: &str| j.get(k).and_then(J::as_array).map_or(0, Vec::len);
    let triangles = w.out.len() / 9;
    Some(GlbMesh {
        triangles,
        objects: w.objects,
        meshes: len("meshes"),
        materials: len("materials"),
        pictures: len("images"),
        preview: Preview { triangles, bounds: if triangles > 0 { Some((w.lo, w.hi)) } else { None }, tris: w.out, colors: w.col },
    })
}
