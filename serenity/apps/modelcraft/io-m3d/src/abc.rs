//! io/abc.js: Alembic caches in, read only (0.7 XF.3). The Ogawa container (`readAbc`) into an object tree with xforms and
//! polygon / subdivision meshes (positions, face counts and indices, uv and N as plain or indexed parameters, facevarying,
//! vertex or uniform scope), and the import of that tree into ModelCraft (`import_abc`): Y up → Z up, faces turned round
//! unless the file's own normals say they were counter-clockwise. The small helpers `half`, `axisAngle` and `metaParse` are
//! in [`crate::formats_small`]. Untrusted input: every position, count and size is checked against the file.
//!
//! A string-typed property is read as the numbers JavaScript makes of its strings; an xform's `.vals` of strings fails with
//! the JavaScript's own TypeError text and string face counts never add up. Known difference: string `P` values with
//! normals present would make JavaScript's `newell` add them as text (not mirrored).

use std::collections::HashMap;

use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh};
use cc_m3d::vec::{IDENT, M4, mmul};
use serde_json::{Map, Value, json};

use crate::formats_small::{axis_angle, half, meta_parse};
use crate::i18n::t;
use crate::meshimp::mark_sharp;
use crate::util::skip as skip_into;

/// `AbcError`: a code (`damaged`, `not_abc`, `unsupported`, `too_big`) and the sentence a person reads.
#[derive(Clone, Debug, PartialEq)]
pub struct AbcError {
    pub code: &'static str,
    pub message: String,
}
impl std::fmt::Display for AbcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for AbcError {}

fn bad(why: &str) -> AbcError {
    AbcError { code: "damaged", message: t("abc.damaged", &[("why", why)]) }
}
fn too_big() -> AbcError {
    AbcError { code: "too_big", message: t("abc.too_big", &[]) }
}

const MAX_OBJECTS: u64 = 200_000;
const MAX_DEPTH: usize = 256;
const MAX_NUMBERS: f64 = 134_217_728.0;
const POD_SIZE: [usize; 14] = [1, 1, 1, 2, 2, 4, 4, 8, 8, 2, 4, 8, 0, 0];
const POD_STRING: u8 = 12;
const POD_WSTRING: u8 = 13;

/// One geometry parameter (uv, N).
#[derive(Clone, Debug, PartialEq)]
pub struct AbcParam {
    pub vals: Option<Vec<f64>>,
    pub indices: Option<Vec<f64>>,
    pub scope: String,
    pub nc: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AbcMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<f64>,
    pub counts: Vec<f64>,
    pub uv: Option<AbcParam>,
    pub n: Option<AbcParam>,
    pub subd: bool,
    pub samples: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AbcNode {
    pub name: String,
    pub schema: String,
    pub matrix: Option<M4>,
    pub inherits: bool,
    pub mesh: Option<AbcMesh>,
    pub children: Vec<AbcNode>,
}

/// What `readAbc` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Abc {
    pub objects: AbcNode,
    pub samples: f64,
    pub times: Vec<f64>,
    pub notes: Vec<(String, f64)>,
    pub file_version: i32,
}

#[derive(Clone, Copy)]
struct Entry {
    data: bool,
    pos: f64,
}

struct Ogawa<'a> {
    b: &'a [u8],
    size: f64,
}

fn u32le(b: &[u8], p: usize) -> u32 {
    b.get(p..p + 4).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn f64le(b: &[u8], p: usize) -> f64 {
    f64::from_bits((u64::from(u32le(b, p + 4)) << 32) | u64::from(u32le(b, p)))
}

impl Ogawa<'_> {
    fn u64(&self, pos: f64) -> Result<Entry, AbcError> {
        if pos < 0.0 || pos + 8.0 > self.size {
            return Err(bad("a position runs past the end of the file"));
        }
        let p = pos as usize;
        let lo = u32le(self.b, p);
        let hi = u32le(self.b, p + 4);
        Ok(Entry { data: hi & 0x8000_0000 != 0, pos: f64::from(hi & 0x7fff_ffff) * 4_294_967_296.0 + f64::from(lo) })
    }
    fn group(&self, pos: f64) -> Result<Vec<Entry>, AbcError> {
        if pos == 0.0 {
            return Ok(Vec::new());
        }
        let n = self.u64(pos)?.pos;
        if n == 0.0 || n > self.size / 8.0 {
            return Err(bad("a group has an impossible number of children"));
        }
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n as usize {
            out.push(self.u64(pos + 8.0 + i as f64 * 8.0)?);
        }
        Ok(out)
    }
    fn data(&self, pos: f64) -> Result<&[u8], AbcError> {
        if pos == 0.0 {
            return Ok(&[]);
        }
        let n = self.u64(pos)?.pos;
        if pos + 8.0 + n > self.size {
            return Err(bad("a block of data runs past the end of the file"));
        }
        let p = pos as usize;
        Ok(&self.b[p + 8..p + 8 + n as usize])
    }
}

type Meta = HashMap<String, String>;

fn meta_of(s: &[u8]) -> Meta {
    meta_parse(&crate::fbx_parse::decode_text(s)).into_iter().collect()
}

#[derive(Clone, Debug)]
struct PropHead {
    kind: u8, // 0 compound, 1 scalar, 2 array
    index: usize,
    pod: u8,
    next: f64,
    first: f64,
    last: f64,
    ts: f64,
    name: String,
    meta: Meta,
}

struct TimeS {
    tpc: f64,
    times: Vec<f64>,
}

enum Sample {
    Num(Vec<f64>),
    Str(Vec<String>),
}

impl Sample {
    /// What JavaScript makes of the elements as numbers.
    fn nums(self) -> Vec<f64> {
        match self {
            Sample::Num(v) => v,
            Sample::Str(v) => v.iter().map(|s| js::str_num(s)).collect(),
        }
    }
}

fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u64 as u32) as i32
}

struct Reader<'a> {
    og: Ogawa<'a>,
    times: Vec<TimeS>,
    metas: Vec<Meta>,
    notes: Vec<(String, f64)>,
    count: u64,
    numbers: f64,
    time: Option<f64>,
    max_samples: f64,
}

fn note(notes: &mut Vec<(String, f64)>, k: String) {
    match notes.iter_mut().find(|(n, _)| *n == k) {
        Some(e) => e.1 += 1.0,
        None => notes.push((k, 1.0)),
    }
}

impl Reader<'_> {
    fn prop_headers(&self, cpos: f64) -> Result<(Vec<Entry>, Vec<PropHead>), AbcError> {
        let kids = self.og.group(cpos)?;
        let Some(last) = kids.last().filter(|k| k.data) else { return Ok((kids, Vec::new())) };
        let d = self.og.data(last.pos)?;
        let mut heads: Vec<PropHead> = Vec::new();
        let mut p = 0usize;
        let need = |p: usize, n: usize| -> Result<(), AbcError> {
            if p + n > d.len() { Err(bad("a property header is cut short")) } else { Ok(()) }
        };
        while p < d.len() {
            need(p, 4)?;
            let info = u32le(d, p);
            p += 4;
            let ptype = info & 3;
            let hint = (info >> 2) & 3;
            if hint == 3 {
                return Err(bad("a property header has a bad size hint"));
            }
            let mut hinted = |p: &mut usize| -> Result<f64, AbcError> {
                match hint {
                    0 => {
                        need(*p, 1)?;
                        let v = f64::from(d[*p]);
                        *p += 1;
                        Ok(v)
                    }
                    1 => {
                        need(*p, 2)?;
                        let v = f64::from(u16::from_le_bytes([d[*p], d[*p + 1]]));
                        *p += 2;
                        Ok(v)
                    }
                    _ => {
                        need(*p, 4)?;
                        let v = f64::from(u32le(d, *p));
                        *p += 4;
                        Ok(v)
                    }
                }
            };
            let mut h = PropHead {
                kind: if ptype == 0 {
                    0
                } else if ptype == 1 {
                    1
                } else {
                    2
                },
                index: heads.len(),
                pod: 0,
                next: 0.0,
                first: 0.0,
                last: 0.0,
                ts: 0.0,
                name: String::new(),
                meta: Meta::new(),
            };
            if ptype != 0 {
                h.pod = ((info >> 4) & 15) as u8;
                if h.pod > 13 {
                    return Err(bad("a property has an unknown data type"));
                }
                h.next = hinted(&mut p)?;
                if info & 0x200 != 0 {
                    h.first = hinted(&mut p)?;
                    h.last = hinted(&mut p)?;
                } else if info & 0x800 != 0 {
                    h.first = 0.0;
                    h.last = 0.0;
                } else {
                    h.first = 1.0;
                    h.last = h.next - 1.0;
                }
                h.ts = if info & 0x100 != 0 { hinted(&mut p)? } else { 0.0 };
                if h.ts >= self.times.len() as f64 && !self.times.is_empty() {
                    return Err(bad("a property names a time sampling that is not there"));
                }
            }
            let nl = hinted(&mut p)? as usize;
            need(p, nl)?;
            if nl == 0 {
                return Err(bad("a property has no name"));
            }
            h.name = crate::fbx_parse::decode_text(&d[p..p + nl]);
            p += nl;
            let mi = ((info >> 20) & 0xff) as usize;
            if mi == 0xff {
                let ml = hinted(&mut p)? as usize;
                need(p, ml)?;
                h.meta = meta_of(&d[p..p + ml]);
                p += ml;
            } else if mi < self.metas.len() {
                h.meta = self.metas[mi].clone();
            } else {
                return Err(bad("a property names metadata that is not there"));
            }
            heads.push(h);
        }
        Ok((kids, heads))
    }

    /// Which stored sample holds sample index i.
    fn stored(h: &PropHead, i: f64) -> f64 {
        if i < h.first {
            return 0.0;
        }
        if h.first == h.last && h.first == 0.0 {
            return 0.0;
        }
        if i >= h.last {
            return h.last - h.first + 1.0;
        }
        i - h.first + 1.0
    }

    /// The sample index nearest `time` for a property with time sampling ts.
    fn sample_at(&self, h: &PropHead) -> f64 {
        let n = h.next;
        let Some(time) = self.time else { return 0.0 };
        if n <= 1.0 {
            return 0.0;
        }
        let Some(t) = (if h.ts >= 0.0 && h.ts.fract() == 0.0 { self.times.get(h.ts as usize) } else { None }) else { return 0.0 };
        let acyclic = !(t.tpc < 1e300);
        let l = t.times.len();
        let at = |i: usize| -> f64 {
            if acyclic {
                t.times.get(i.min(l.saturating_sub(1))).copied().unwrap_or(f64::NAN)
            } else {
                t.times.get(i % l).copied().unwrap_or(f64::NAN) + (i / l) as f64 * t.tpc
            }
        };
        let (mut best, mut bd) = (0usize, f64::INFINITY);
        let lim = js::min(n, 1e6) as usize;
        for i in 0..lim {
            let dd = (at(i) - time).abs();
            if dd < bd {
                bd = dd;
                best = i;
            }
        }
        best as f64
    }

    /// One sample of a scalar or array property → numbers or strings (None: no data).
    fn sample(&mut self, kids: &[Entry], h: &PropHead, i: f64) -> Result<Option<Sample>, AbcError> {
        let g = kids.get(h.index).filter(|g| !g.data).ok_or_else(|| bad("a property is missing its data"))?;
        let sk = self.og.group(g.pos)?;
        if h.next == 0.0 {
            return Ok(None);
        }
        let k = Self::stored(h, js::min(i, h.next - 1.0));
        let di = if h.kind == 2 { k * 2.0 } else { k };
        let de = if di >= 0.0 && di.fract() == 0.0 { sk.get(di as usize).filter(|e| e.data) } else { None }
            .ok_or_else(|| bad("a property sample is missing"))?;
        let d = self.og.data(de.pos)?;
        if d.is_empty() {
            return Ok(None);
        }
        if d.len() < 16 {
            return Err(bad("a property sample is shorter than its hash"));
        }
        let body = &d[16..];
        if h.pod == POD_STRING {
            let text = crate::fbx_parse::decode_text(body);
            let mut parts: Vec<String> = text.split('\0').map(str::to_string).collect();
            parts.pop();
            return Ok(Some(Sample::Str(parts)));
        }
        if h.pod == POD_WSTRING {
            return Ok(None);
        }
        let size = POD_SIZE[usize::from(h.pod)];
        let n = body.len() / size;
        self.numbers -= n as f64;
        if self.numbers < 0.0 {
            return Err(too_big());
        }
        let mut out = Vec::with_capacity(n);
        for q in 0..n {
            let o = q * size;
            let v = match h.pod {
                0 | 1 => f64::from(body[o]),
                2 => f64::from(body[o] as i8),
                3 => f64::from(u16::from_le_bytes([body[o], body[o + 1]])),
                4 => f64::from(i16::from_le_bytes([body[o], body[o + 1]])),
                5 | 7 => f64::from(u32le(body, o)),
                6 | 8 => f64::from(u32le(body, o) as i32),
                9 => f64::from(half(i32::from(u16::from_le_bytes([body[o], body[o + 1]]))) as f32),
                10 => f64::from(f32::from_bits(u32le(body, o))),
                _ => f64le(body, o),
            };
            out.push(v);
        }
        Ok(Some(Sample::Num(out)))
    }

    /// A geometry parameter (uv, N): an array property, or a compound with .vals + .indices.
    fn param(&mut self, kids: &[Entry], heads: &[PropHead], name: &str, nc: usize) -> Result<Option<AbcParam>, AbcError> {
        let Some(h) = heads.iter().find(|x| x.name == name) else { return Ok(None) };
        let scope = |m: &Meta| m.get("geoScope").filter(|s| !s.is_empty()).cloned();
        if h.kind == 2 {
            let at = self.sample_at(h);
            let vals = self.sample(kids, h, at)?.map(Sample::nums);
            return Ok(Some(AbcParam { vals, indices: None, scope: scope(&h.meta).unwrap_or_else(|| "fvr".into()), nc }));
        }
        if h.kind != 0 {
            return Ok(None);
        }
        let pos = kids.get(h.index).ok_or_else(undefined_pos)?.pos;
        let (sk, sh) = self.prop_headers(pos)?;
        let Some(vh) = sh.iter().find(|x| x.name == ".vals") else { return Ok(None) };
        let ih = sh.iter().find(|x| x.name == ".indices");
        let at = self.sample_at(vh);
        let vals = self.sample(&sk, vh, at)?.map(Sample::nums);
        let indices = match ih {
            Some(ih) => {
                let at = self.sample_at(ih);
                self.sample(&sk, ih, at)?.map(Sample::nums)
            }
            None => None,
        };
        Ok(Some(AbcParam { vals, indices, scope: scope(&h.meta).or_else(|| scope(&vh.meta)).unwrap_or_else(|| "fvr".into()), nc }))
    }

    fn read_object(&mut self, pos: f64, depth: usize, name: String, meta: &Meta) -> Result<AbcNode, AbcError> {
        self.count += 1;
        if depth > MAX_DEPTH || self.count > MAX_OBJECTS {
            return Err(too_big());
        }
        let kids = self.og.group(pos)?;
        let schema = meta.get("schema").cloned().unwrap_or_default();
        let mut node = AbcNode { name, schema, matrix: None, inherits: true, mesh: None, children: Vec::new() };
        // headers of the children
        let mut heads: Vec<(String, Meta)> = Vec::new();
        if let Some(last) = kids.last().filter(|k| k.data) {
            let d = self.og.data(last.pos)?;
            let end = d.len() as i64 - 32;
            let mut p = 0usize;
            let cut = || bad("an object header is cut short");
            while (p as i64) < end {
                if (p + 4) as i64 > end {
                    return Err(cut());
                }
                let nl = u32le(d, p) as usize;
                p += 4;
                if nl == 0 || (p + nl + 1) as i64 > end {
                    return Err(cut());
                }
                let nm = crate::fbx_parse::decode_text(&d[p..p + nl]);
                p += nl;
                let mi = usize::from(d[p]);
                p += 1;
                let md: Meta = if mi == 0xff {
                    if (p + 4) as i64 > end {
                        return Err(cut());
                    }
                    let ml = u32le(d, p) as usize;
                    p += 4;
                    if (p + ml) as i64 > end {
                        return Err(cut());
                    }
                    let m = meta_of(&d[p..p + ml]);
                    p += ml;
                    m
                } else if mi < self.metas.len() {
                    self.metas[mi].clone()
                } else {
                    return Err(bad("an object names metadata that is not there"));
                };
                heads.push((nm, md));
            }
        }
        // properties
        if let Some(k0) = kids.first().filter(|k| !k.data && k.pos != 0.0) {
            let (pkids, pheads) = self.prop_headers(k0.pos)?;
            let s = node.schema.clone();
            let geom_name = if s.starts_with("AbcGeom_Xform") {
                ".xform".to_string()
            } else {
                let title = meta.get("schemaObjTitle").cloned().unwrap_or_default();
                title.split(':').nth(1).filter(|x| !x.is_empty()).unwrap_or(".geom").to_string()
            };
            let gh = pheads.iter().find(|h| h.name == geom_name && h.kind == 0);
            if let Some(gh) = gh {
                let gpos = pkids.get(gh.index).ok_or_else(undefined_pos)?.pos;
                let (gk, gheads) = self.prop_headers(gpos)?;
                if s.starts_with("AbcGeom_Xform") {
                    self.read_xform(&mut node, &gk, &gheads)?;
                } else if s.starts_with("AbcGeom_PolyMesh") || s.starts_with("AbcGeom_SubD") {
                    self.read_mesh(&mut node, &gk, &gheads, s.starts_with("AbcGeom_SubD"))?;
                } else if !s.is_empty() {
                    let kind = strip_version(s.strip_prefix("AbcGeom_").unwrap_or(&s));
                    note(&mut self.notes, t("abc.note.kind", &[("kind", &kind)]));
                }
            } else if !s.is_empty() && !s.starts_with("AbcGeom_Xform") {
                note(&mut self.notes, t("abc.note.kind", &[("kind", &s)]));
            }
        }
        for (i, (nm, md)) in heads.into_iter().enumerate() {
            let c = kids.get(i + 1).filter(|c| !c.data).ok_or_else(|| bad("an object is missing a child"))?;
            let child = self.read_object(c.pos, depth + 1, nm, &md)?;
            node.children.push(child);
        }
        Ok(node)
    }

    fn read_xform(&mut self, node: &mut AbcNode, gk: &[Entry], gheads: &[PropHead]) -> Result<(), AbcError> {
        let ops_h = gheads.iter().find(|h| h.name == ".ops");
        let vals_h = gheads.iter().find(|h| h.name == ".vals");
        let inh_h = gheads.iter().find(|h| h.name == ".inherits");
        if let Some(ih) = inh_h {
            let at = self.sample_at(ih);
            let v = self.sample(gk, ih, at)?.map(Sample::nums);
            node.inherits = v.is_none_or(|v| v.first().is_none_or(|x| *x != 0.0));
        }
        let (Some(ops_h), Some(vals_h)) = (ops_h, vals_h) else {
            node.matrix = Some(IDENT);
            return Ok(());
        };
        self.max_samples = js::max(self.max_samples, if js::truthy(vals_h.next) { vals_h.next } else { 1.0 });
        let ops = self.sample(gk, ops_h, 0.0)?.map(Sample::nums).unwrap_or_default();
        let at = self.sample_at(vals_h);
        let vals_s = self.sample(gk, vals_h, at)?;
        let vals_is_str = matches!(vals_s, Some(Sample::Str(_)));
        let vals = vals_s.map(Sample::nums).unwrap_or_default();
        let mut m = IDENT;
        let mut c = 0usize;
        for op in ops {
            let ty = to_int32(op) >> 4;
            let mut take = |n: usize| -> Result<Vec<f64>, AbcError> {
                if c + n > vals.len() {
                    return Err(bad("an xform has too few values for its operations"));
                }
                if vals_is_str {
                    return Err(AbcError { code: "type", message: "vals.subarray is not a function".into() });
                }
                let v = vals[c..c + n].to_vec();
                c += n;
                Ok(v)
            };
            let mm: M4 = match ty {
                0 => {
                    let v = take(3)?;
                    [v[0], 0.0, 0.0, 0.0, 0.0, v[1], 0.0, 0.0, 0.0, 0.0, v[2], 0.0, 0.0, 0.0, 0.0, 1.0]
                }
                1 => {
                    let v = take(3)?;
                    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, v[0], v[1], v[2], 1.0]
                }
                2 => {
                    let v = take(4)?;
                    axis_angle([v[0], v[1], v[2]], v[3])
                }
                3 => {
                    let v = take(16)?;
                    let mut a = [0.0; 16];
                    a.copy_from_slice(&v);
                    a
                }
                4 => axis_angle([1.0, 0.0, 0.0], take(1)?[0]),
                5 => axis_angle([0.0, 1.0, 0.0], take(1)?[0]),
                6 => axis_angle([0.0, 0.0, 1.0], take(1)?[0]),
                _ => return Err(bad("an xform has an unknown operation")),
            };
            m = mmul(&m, &mm);
        }
        if !m.iter().all(|x| x.is_finite()) {
            return Err(bad("an xform is not a number"));
        }
        node.matrix = Some(m);
        Ok(())
    }

    fn read_mesh(&mut self, node: &mut AbcNode, gk: &[Entry], gheads: &[PropHead], subd: bool) -> Result<(), AbcError> {
        let p = gheads.iter().find(|h| h.name == "P");
        let fi = gheads.iter().find(|h| h.name == ".faceIndices");
        let fc = gheads.iter().find(|h| h.name == ".faceCounts");
        let (Some(p), Some(fi), Some(fc)) = (p, fi, fc) else { return Ok(()) };
        self.max_samples = js::max(self.max_samples, if js::truthy(p.next) { p.next } else { 1.0 });
        let at = self.sample_at(p);
        let pos = self.sample(gk, p, at)?;
        let at = self.sample_at(fi);
        let idx = self.sample(gk, fi, at)?;
        let at = self.sample_at(fc);
        let cnt = self.sample(gk, fc, at)?;
        let (Some(pos), Some(idx), Some(cnt)) = (pos, idx, cnt) else { return Ok(()) };
        // JavaScript adds string face sizes to a number as text, so the sum is never the corner count
        let cnt_text = matches!(&cnt, Sample::Str(v) if !v.is_empty());
        let (pos, idx, cnt) = (pos.nums(), idx.nums(), cnt.nums());
        if pos.len() % 3 != 0 {
            return Err(bad("a mesh has positions that are not points"));
        }
        let mut sum = 0.0;
        for c in &cnt {
            if *c < 0.0 {
                return Err(bad("a mesh has a negative face size"));
            }
            sum += c;
        }
        if cnt_text || sum != idx.len() as f64 {
            return Err(bad("a mesh's face sizes do not add up to its corners"));
        }
        let nv = (pos.len() / 3) as f64;
        for i in &idx {
            if *i < 0.0 || *i >= nv {
                return Err(bad("a mesh corner points past its points"));
            }
        }
        for v in &pos {
            if !(v.abs() < 1e8) {
                return Err(bad("a mesh point is not a sane number"));
            }
        }
        let uv = match self.param(gk, gheads, "uv", 2)? {
            Some(u) => Some(u),
            None => self.param(gk, gheads, "st", 2)?,
        };
        let n = self.param(gk, gheads, "N", 3)?;
        node.mesh = Some(AbcMesh {
            positions: pos,
            indices: idx,
            counts: cnt,
            uv,
            n,
            subd,
            samples: if js::truthy(p.next) { p.next } else { 1.0 },
        });
        Ok(())
    }
}

fn undefined_pos() -> AbcError {
    AbcError { code: "type", message: "Cannot read properties of undefined (reading 'pos')".into() }
}

/// `.replace(/_v\d+$/, '')`.
fn strip_version(s: &str) -> String {
    let b = s.as_bytes();
    let n = b.iter().rev().take_while(|c| c.is_ascii_digit()).count();
    if n > 0 && s.len() > n + 1 && s[..s.len() - n].ends_with("_v") { s[..s.len() - n - 2].to_string() } else { s.to_string() }
}

/// `readAbc(bytes, { time })`.
pub fn read_abc(b: &[u8], time: Option<f64>) -> Result<Abc, AbcError> {
    if b.len() >= 8 && b[0] == 0x89 && b[1] == 0x48 && b[2] == 0x44 && b[3] == 0x46 {
        return Err(AbcError { code: "unsupported", message: t("abc.hdf5", &[]) });
    }
    if b.len() < 16 || &b[..5] != b"Ogawa" {
        return Err(AbcError { code: "not_abc", message: t("abc.not_abc", &[]) });
    }
    if b[5] != 0xff {
        return Err(bad(&t("abc.why.not_closed", &[])));
    }
    let version = (u32::from(b[6]) << 8) | u32::from(b[7]);
    if version != 1 {
        return Err(AbcError { code: "unsupported", message: t("abc.version", &[("version", &version.to_string())]) });
    }
    let og = Ogawa { b, size: b.len() as f64 };
    let root = og.u64(8.0)?;
    let top = og.group(root.pos)?;
    if top.len() < 6 || !top[0].data || !top[1].data || top[2].data || !top[3].data || !top[4].data || !top[5].data {
        return Err(bad("the archive is not laid out as Alembic"));
    }
    let v0 = og.data(top[0].pos)?;
    let file_version = if v0.len() == 4 { u32le(v0, 0) as i32 } else { -1 };
    if !(0..=1).contains(&file_version) {
        return Err(AbcError { code: "unsupported", message: t("abc.version", &[("version", &file_version.to_string())]) });
    }
    let mut times: Vec<TimeS> = Vec::new();
    {
        let d = og.data(top[4].pos)?;
        let mut p = 0usize;
        while p < d.len() {
            if p + 16 > d.len() {
                return Err(bad("the time samplings are cut short"));
            }
            let tpc = f64le(d, p + 4);
            let n = u32le(d, p + 12) as usize;
            p += 16;
            if n < 1 || p + n * 8 > d.len() {
                return Err(bad("the time samplings are cut short"));
            }
            let st: Vec<f64> = (0..n).map(|i| f64le(d, p + i * 8)).collect();
            p += n * 8;
            times.push(TimeS { tpc, times: st });
        }
    }
    let mut metas: Vec<Meta> = vec![Meta::new()];
    {
        let d = og.data(top[5].pos)?;
        let mut p = 0usize;
        while p < d.len() {
            let n = usize::from(d[p]);
            p += 1;
            if p + n > d.len() {
                return Err(bad("the shared metadata is cut short"));
            }
            metas.push(meta_of(&d[p..p + n]));
            p += n;
        }
    }
    let mut rd = Reader { og, times, metas, notes: Vec::new(), count: 0, numbers: MAX_NUMBERS, time, max_samples: 1.0 };
    let top_node = rd.read_object(top[2].pos, 0, "ABC".into(), &Meta::new())?;
    let mut all: Vec<f64> = Vec::new();
    for ts in &rd.times {
        for x in &ts.times {
            if !all.iter().any(|y| y == x || (y.is_nan() && x.is_nan())) {
                all.push(*x);
            }
        }
    }
    js::sort_by(&mut all, |a, b| a - b);
    Ok(Abc { objects: top_node, samples: rd.max_samples, times: all, notes: rd.notes, file_version })
}

// ------------------------------------------------------------------------------------------------- import

const C: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const CI: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `conj(m)` = C·M·C⁻¹.
pub fn conj(m: &M4) -> M4 {
    mmul(&C, &mmul(m, &CI))
}

/// `cleanName(s, d)` of abc.js.
pub fn clean_name(s: &str, d: Option<&str>) -> String {
    let dflt = d.filter(|x| !x.is_empty());
    let pick = if !s.is_empty() { s } else { dflt.unwrap_or("Alembic import") };
    let cleaned: String = pick.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let cut = js::slice16(js::trim(&cleaned), 120);
    if !cut.is_empty() { cut } else { dflt.unwrap_or("Alembic import").to_string() }
}

/// What `importAbc` returns: the group (not placed) and the report.
#[derive(Clone, Debug)]
pub struct AbcImported {
    pub def: String,
    pub report: Map<String, Value>,
}

struct Imp<'a> {
    top: String,
    meshes: f64,
    faces: f64,
    vertices: f64,
    groups: f64,
    flipped: f64,
    skipped: Map<String, Value>,
    root: &'a AbcNode,
}

impl Imp<'_> {
    fn place(&mut self, model: &mut Model, node: &AbcNode, parent: &str, depth: usize) {
        if depth > 256 {
            return;
        }
        let local = node.matrix.unwrap_or(IDENT);
        let mut def = parent.to_string();
        let m = conj(&local);
        if !node.inherits {
            def = self.top.clone();
        }
        if let Some(mm) = &node.mesh {
            if let Some(md) = self.build_mesh(mm) {
                let (faces, verts) = (md.face_count() as f64, md.vertex_count() as f64);
                let d = model.new_mesh_def(md, Some(&clean_name(&node.name, Some(&t("abc.mesh", &[])))));
                if let Some(pd) = model.def_mut(&def) {
                    cc_m3d::model::place(pd, &d, &m);
                }
                self.meshes += 1.0;
                self.faces += faces;
                self.vertices += verts;
            }
            if !node.children.is_empty() {
                let g = model.new_def("group", Some(&clean_name(&node.name, Some(&t("abc.mesh", &[])))));
                if let Some(pd) = model.def_mut(&def) {
                    cc_m3d::model::place(pd, &g, &m);
                }
                for c in &node.children {
                    self.place(model, c, &g, depth + 1);
                }
            }
            return;
        }
        if node.children.is_empty() {
            return;
        }
        if std::ptr::eq(node, self.root) {
            let top = self.top.clone();
            for c in &node.children {
                self.place(model, c, &top, depth + 1);
            }
            return;
        }
        let g = model.new_def("group", Some(&clean_name(&node.name, Some(&t("abc.group", &[])))));
        self.groups += 1.0;
        if let Some(pd) = model.def_mut(&def) {
            cc_m3d::model::place(pd, &g, &m);
        }
        for c in &node.children {
            self.place(model, c, &g, depth + 1);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn build_mesh(&mut self, m: &AbcMesh) -> Option<Mesh> {
        let nv = m.positions.len() / 3;
        let mut pts = vec![0.0; nv * 3];
        for i in 0..nv {
            pts[i * 3] = m.positions[i * 3];
            pts[i * 3 + 1] = -m.positions[i * 3 + 2];
            pts[i * 3 + 2] = m.positions[i * 3 + 1];
        }
        let nf = m.counts.len();
        let mut starts = vec![0usize; nf + 1];
        for f in 0..nf {
            starts[f + 1] = starts[f] + m.counts[f] as usize;
        }
        let nf_arr = m.n.as_ref().and_then(|p| expand(p, &m.indices, &starts));
        let mut reverse = true;
        if let Some(nfa) = &nf_arr {
            let (mut agree, mut disagree) = (0, 0);
            for f in 0..nf.min(2000) {
                let n = newell(&m.positions, &m.indices, starts[f], m.counts[f] as usize);
                let (mut fx, mut fy, mut fz) = (0.0, 0.0, 0.0);
                for c in starts[f]..starts[f + 1] {
                    fx += nfa[c * 3];
                    fy += nfa[c * 3 + 1];
                    fz += nfa[c * 3 + 2];
                }
                let d = n[0] * fx + n[1] * fy + n[2] * fz;
                if d > 0.0 {
                    agree += 1;
                } else if d < 0.0 {
                    disagree += 1;
                }
            }
            reverse = disagree >= agree;
        }
        if !reverse {
            self.flipped += 1.0;
        }
        let fc: Vec<usize> = m.counts.iter().map(|c| *c as usize).collect();
        let mut fi = vec![0i32; m.indices.len()];
        let mut src = vec![0usize; m.indices.len()];
        let mut o = 0;
        for f in 0..nf {
            for k in 0..fc[f] {
                let c = if reverse { starts[f + 1] - 1 - k } else { starts[f] + k };
                fi[o] = m.indices[c] as i32;
                src[o] = c;
                o += 1;
            }
        }
        let keep: Vec<usize> = (0..nf).filter(|f| fc[*f] >= 3).collect();
        let small = t("abc.note.small_faces", &[]);
        if keep.len() < nf {
            skip_into(&mut self.skipped, &small, (nf - keep.len()) as f64);
        }
        if keep.is_empty() {
            return None;
        }
        let fck: Vec<i32> = keep.iter().map(|f| fc[*f] as i32).collect();
        let mut fik: Vec<i32> = Vec::new();
        let mut srck: Vec<usize> = Vec::new();
        for &f in &keep {
            for k in 0..fc[f] {
                fik.push(fi[starts[f] + k]);
                srck.push(src[starts[f] + k]);
            }
        }
        let corners = fik.len();
        let mut mesh = Mesh::new();
        let bk = mesh.bulk(&pts, nv, &fck, &fik).ok()?;
        if bk.dropped > 0 {
            skip_into(&mut self.skipped, &small, bk.dropped as f64);
        }
        let uvf = m.uv.as_ref().and_then(|p| expand(p, &m.indices, &starts));
        let nh = mesh.nh;
        let mut uv_arr = uvf.as_ref().map(|_| vec![0.0; nh * 2]);
        let mut nr_arr = nf_arr.as_ref().map(|_| vec![0.0; nh * 3]);
        for k in 0..corners {
            let h = bk.corner_of.get(k).copied().unwrap_or(-1);
            if h < 0 {
                continue;
            }
            let h = h as usize;
            let c = srck[k];
            if let (Some(uv), Some(a)) = (uvf.as_ref(), uv_arr.as_mut()) {
                a[h * 2] = uv[c * 2];
                a[h * 2 + 1] = uv[c * 2 + 1];
            }
            if let (Some(n), Some(a)) = (nf_arr.as_ref(), nr_arr.as_mut()) {
                let (x, y, z) = (n[c * 3], n[c * 3 + 1], n[c * 3 + 2]);
                let l = js::or(js::hypot3(x, y, z), 1.0);
                a[h * 3] = f64::from((x / l) as f32);
                a[h * 3 + 1] = f64::from((-z / l) as f32);
                a[h * 3 + 2] = f64::from((y / l) as f32);
            }
        }
        let put = |mesh: &mut Mesh, name: &str, size: usize, data: &[f64]| {
            if mesh.add_attr(name, Domain::Corner, size, AttrType::F32, 0.0).is_ok() {
                if let Some(l) = mesh.layers.iter_mut().find(|l| l.name == name) {
                    for (d, s) in l.data.iter_mut().zip(data) {
                        *d = *s;
                    }
                }
            }
        };
        if let Some(a) = &uv_arr {
            put(&mut mesh, "uv", 2, a);
        }
        if let Some(a) = &nr_arr {
            put(&mut mesh, "normal", 3, a);
        }
        mark_sharp(&mut mesh, nr_arr.as_deref(), None);
        Some(mesh)
    }
}

/// A geometry parameter as one value per file corner (facevarying), from facevarying, vertex or uniform scope.
fn expand(p: &AbcParam, indices: &[f64], starts: &[usize]) -> Option<Vec<f64>> {
    let vals = p.vals.as_ref()?;
    let nc = p.nc;
    let corners = indices.len();
    let mut out = vec![0.0; corners * nc];
    let nvals = vals.len() as f64 / nc as f64;
    let at = |i: f64| -> Option<f64> {
        match &p.indices {
            Some(ix) => {
                if i >= 0.0 && i.fract() == 0.0 {
                    ix.get(i as usize).copied()
                } else {
                    None
                }
            }
            None => Some(i),
        }
    };
    for f in 0..starts.len().saturating_sub(1) {
        for c in starts[f]..starts[f + 1] {
            let i: Option<f64> = match p.scope.as_str() {
                "vtx" | "var" => at(indices[c]),
                "uni" => at(f as f64),
                "con" => at(0.0),
                _ => at(c as f64),
            };
            let i = i?;
            if !(i >= 0.0 && i < nvals) {
                return None;
            }
            for k in 0..nc {
                out[c * nc + k] = f64::from(vals.get(i as usize * nc + k).copied().unwrap_or(f64::NAN) as f32);
            }
        }
    }
    Some(out)
}

fn newell(p: &[f64], idx: &[f64], s: usize, n: usize) -> [f64; 3] {
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    let g = |i: usize| p.get(i).copied().unwrap_or(f64::NAN);
    for k in 0..n {
        let a = idx[s + k] as usize * 3;
        let b = idx[s + ((k + 1) % n)] as usize * 3;
        x += (g(a + 1) - g(b + 1)) * (g(a + 2) + g(b + 2));
        y += (g(a + 2) - g(b + 2)) * (g(a) + g(b));
        z += (g(a) - g(b)) * (g(a + 1) + g(b + 1));
    }
    [x, y, z]
}

/// `importAbc(model, abc, name)` → the group (not placed) and the report.
pub fn import_abc(model: &mut Model, abc: &Abc, name: &str) -> AbcImported {
    let mut skipped = Map::new();
    for (k, n) in &abc.notes {
        skipped.insert(k.clone(), json!(n));
    }
    let top = model.new_def("group", Some(&clean_name(name, None)));
    let mut imp = Imp { top: top.clone(), meshes: 0.0, faces: 0.0, vertices: 0.0, groups: 0.0, flipped: 0.0, skipped, root: &abc.objects };
    imp.place(model, &abc.objects, &top, 0);
    let mut r = Map::new();
    r.insert("meshes".into(), json!(imp.meshes));
    r.insert("faces".into(), json!(imp.faces));
    r.insert("vertices".into(), json!(imp.vertices));
    r.insert("groups".into(), json!(imp.groups));
    r.insert("samples".into(), json!(abc.samples));
    r.insert("times".into(), json!(abc.times.len()));
    r.insert("flipped".into(), json!(imp.flipped));
    r.insert("skipped".into(), Value::Object(imp.skipped));
    AbcImported { def: top, report: r }
}
