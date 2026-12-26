//! io/gltf-write.js `exportGltf(model, { lights, cameras, gameSet })`: ModelCraft → glTF 2.0 binary, the 0.16 writer. One glTF mesh
//! per definition (and placement paint), one node per placement under a root node that turns Z up into Y up; mesh definitions
//! write their own triangles with corner normals, `uv` / `uv.1` / `color` layers; paints become materials (colour, library
//! material, embedded image texture); lamps become KHR_lights_punctual lights, scenes become cameras; game-set members
//! (`X_LOD1`, `UCX_X_01`…) are left out or written by `gameSet`. It sits beside the 0.5 [`crate::gltf::export_glb`], which stays.
//!
//! Not ported, because the Rust model has no field for them: the placement's `userText` (written to the node's `extras`) and a
//! mesh definition's baked `maps` (normal / occlusion textures). Models read by this kernel never carry either.
//! Where it differs: the number of nodes is capped at four million (the JavaScript would run out of memory first), and the
//! game-set rules (`setMembers`, `leaveOutMember`) are written here without a regular-expression engine.

use std::collections::HashMap;

use cc_m3d::Model;
use cc_m3d::def::{Def, face_normal, face_tris};
use cc_m3d::edges::smooth_normals;
use cc_m3d::js;
use cc_m3d::mesh_paint::corner_color;
use cc_m3d::paint::{image_id, image_uv, is_image_paint, is_material_paint};
use cc_m3d::vec::{M4, P3, cross, len, sub};

use crate::Res;
use crate::formats_small::aim;
use crate::gltf::{Z2Y, hex_to_linear, is_ident_m};
use crate::i18n::t;
use crate::jsx::base64_node;
use crate::num::js_num;
use crate::stl::f32_of;
use crate::util::paint_hex;

/// Most nodes an export writes.
const MAX_NODES: usize = 4_000_000;

/// A JSON value with its keys in the order the JavaScript made them.
enum J {
    N(f64),
    S(String),
    B(bool),
    A(Vec<J>),
    O(Vec<(&'static str, J)>),
}

impl J {
    fn ints(xs: &[usize]) -> J {
        J::A(xs.iter().map(|x| J::N(*x as f64)).collect())
    }
    fn nums(xs: &[f64]) -> J {
        J::A(xs.iter().map(|x| J::N(*x)).collect())
    }
    fn s(x: &str) -> J {
        J::S(x.to_string())
    }
    /// `JSON.stringify`.
    fn write(&self, o: &mut String) {
        match self {
            J::N(x) => {
                if x.is_finite() {
                    js_num(*x, o);
                } else {
                    o.push_str("null");
                }
            }
            J::B(b) => o.push_str(if *b { "true" } else { "false" }),
            J::S(s) => {
                let mut w = cc_m3d::json::Out::new(false);
                w.str(s);
                o.push_str(&w.s);
            }
            J::A(a) => {
                o.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    v.write(o);
                }
                o.push(']');
            }
            J::O(f) => {
                o.push('{');
                for (i, (k, v)) in f.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    J::s(k).write(o);
                    o.push(':');
                    v.write(o);
                }
                o.push('}');
            }
        }
    }
}

/// What `exportGltf` reports.
#[derive(Clone, Debug, Default)]
pub struct GltfReport {
    pub meshes: usize,
    pub triangles: usize,
    pub materials: usize,
    pub textures: usize,
    pub lights: usize,
    pub cameras: usize,
    /// What was left out, by the text the page shows, in the order met.
    pub skipped: Vec<(String, usize)>,
}

/// The options of `exportGltf`: `lights` and `cameras` default to true; `game_set` true writes levels of detail and collision
/// shapes also on hidden tags, false leaves them out, None follows the model.
#[derive(Clone, Copy, Debug)]
pub struct GltfOpts {
    pub lights: bool,
    pub cameras: bool,
    pub game_set: Option<bool>,
}

impl Default for GltfOpts {
    fn default() -> Self {
        Self { lights: true, cameras: true, game_set: None }
    }
}

/// `{ bytes, report }`.
#[derive(Clone, Debug)]
pub struct GltfOut {
    pub bytes: Vec<u8>,
    pub report: GltfReport,
}

#[derive(Default)]
struct Node {
    name: String,
    matrix: Option<M4>,
    mesh: Option<usize>,
    children: Vec<usize>,
    light: Option<usize>,
    camera: Option<usize>,
}

/// Corner lists that share a vertex where every attribute is the same.
#[derive(Default)]
struct Bucket {
    pos: Vec<f64>,
    nor: Vec<f64>,
    uv: Option<Vec<f64>>,
    uv1: Option<Vec<f64>>,
    col: Option<Vec<f64>>,
    idx: Vec<u32>,
    keys: HashMap<String, u32>,
}

impl Bucket {
    fn corner(&mut self, p: P3, n: P3, uv: Option<[f64; 2]>, uv1: Option<[f64; 2]>, col: Option<[f64; 4]>) {
        let mut k = format!(
            "{},{},{}|{},{},{}",
            js::num_str(p[0]),
            js::num_str(p[1]),
            js::num_str(p[2]),
            js::to_fixed(n[0], 5),
            js::to_fixed(n[1], 5),
            js::to_fixed(n[2], 5)
        );
        if let Some(u) = uv {
            k.push_str(&format!("|{},{}", js::num_str(u[0]), js::num_str(u[1])));
        }
        if let Some(u) = uv1 {
            k.push_str(&format!("|{},{}", js::num_str(u[0]), js::num_str(u[1])));
        }
        if let Some(c) = col {
            k.push('|');
            k.push_str(&c.iter().map(|x| js::num_str(*x)).collect::<Vec<_>>().join(","));
        }
        let i = match self.keys.get(&k) {
            Some(i) => *i,
            None => {
                let i = u32::try_from(self.pos.len() / 3).unwrap_or(u32::MAX);
                self.keys.insert(k, i);
                self.pos.extend_from_slice(&p);
                self.nor.extend_from_slice(&n);
                if let Some(u) = uv {
                    self.uv.get_or_insert_with(Vec::new).extend_from_slice(&[u[0], 1.0 - u[1]]);
                }
                if let Some(u) = uv1 {
                    self.uv1.get_or_insert_with(Vec::new).extend_from_slice(&[u[0], 1.0 - u[1]]);
                }
                if let Some(c) = col {
                    self.col.get_or_insert_with(Vec::new).extend_from_slice(&c);
                }
                i
            }
        };
        self.idx.push(i);
    }
}

struct W<'m> {
    model: &'m Model,
    opts: GltfOpts,
    report: GltfReport,
    nodes: Vec<Node>,
    meshes: Vec<J>,
    materials: Vec<J>,
    textures: Vec<J>,
    images: Vec<J>,
    samplers: Vec<J>,
    accessors: Vec<J>,
    views: Vec<J>,
    ext_used: Vec<&'static str>,
    bin: Vec<u8>,
    tex_of: HashMap<String, Option<usize>>,
    mat_of: HashMap<String, usize>,
    mesh_of: HashMap<String, Option<usize>>,
    off: std::collections::HashSet<String>,
}

fn is_member_name(n: &str, bases: &[String]) -> bool {
    let units = |s: &str| s.encode_utf16().count();
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let has_nl = |s: &str| s.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    // /^U(?:CX|BX)_(.+)_\d{2,3}$/
    let ucx = (|| {
        let rest = n.strip_prefix("UCX_").or_else(|| n.strip_prefix("UBX_"))?;
        let us = rest.rfind('_')?;
        let (base, tail) = (rest.get(..us)?, rest.get(us + 1..)?);
        if base.is_empty() || has_nl(base) || !digits(tail) || !(2..=3).contains(&units(tail)) {
            return None;
        }
        Some(base.to_string())
    })();
    let base = ucx.or_else(|| {
        // /^(.+)_LOD[1-9]\d?$/
        let i = n.rfind("_LOD")?;
        let (base, tail) = (n.get(..i)?, n.get(i + 4..)?);
        let mut b = tail.bytes();
        let first = b.next()?;
        let ok = (b'1'..=b'9').contains(&first) && b.len() <= 1 && b.all(|c| c.is_ascii_digit());
        if base.is_empty() || has_nl(base) || !ok {
            return None;
        }
        Some(base.to_string())
    });
    base.is_some_and(|b| bases.contains(&b))
}

/// `setMembers(model, def)`: the placements that are levels of detail or collision shapes of an object standing beside them.
fn set_members(model: &Model, def: &Def) -> Vec<f64> {
    if def.insts.is_empty() {
        return Vec::new();
    }
    let name_of = |i: &cc_m3d::def::Inst| match i.name.as_deref() {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => model.defs.get(&i.def).map(|d| d.name.clone()).unwrap_or_default(),
    };
    let names: Vec<(f64, String)> = def.insts.iter().map(|(id, i)| (id, name_of(i))).collect();
    let bases: Vec<String> = names
        .iter()
        .filter(|(_, n)| n.encode_utf16().count() > 5)
        .filter_map(|(_, n)| n.strip_suffix("_LOD0").map(str::to_string))
        .collect();
    if bases.is_empty() {
        return Vec::new();
    }
    names.iter().filter(|(_, n)| is_member_name(n, &bases)).map(|(id, _)| *id).collect()
}

impl W<'_> {
    fn skip(&mut self, k: String) {
        match self.report.skipped.iter_mut().find(|(n, _)| *n == k) {
            Some((_, c)) => *c += 1,
            None => self.report.skipped.push((k, 1)),
        }
    }
    fn push_view(&mut self, bytes: &[u8], target: u32) -> usize {
        let pad = (4 - self.bin.len() % 4) % 4;
        self.bin.resize(self.bin.len() + pad, 0);
        let mut v = vec![("buffer", J::N(0.0)), ("byteOffset", J::N(self.bin.len() as f64)), ("byteLength", J::N(bytes.len() as f64))];
        if target != 0 {
            v.push(("target", J::N(f64::from(target))));
        }
        self.views.push(J::O(v));
        self.bin.extend_from_slice(bytes);
        self.views.len() - 1
    }
    fn acc_f32(&mut self, data: &[f32], nc: usize, ty: &'static str, minmax: bool) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.push_view(&bytes, 34962);
        let mut a = vec![
            ("bufferView", J::N(view as f64)),
            ("componentType", J::N(5126.0)),
            ("count", J::N((data.len() / nc) as f64)),
            ("type", J::s(ty)),
        ];
        if minmax {
            let mut min = vec![f64::INFINITY; nc];
            let mut max = vec![f64::NEG_INFINITY; nc];
            for (i, v) in data.iter().enumerate() {
                let v = f64::from(*v);
                let k = i % nc;
                if let (Some(mn), Some(mx)) = (min.get_mut(k), max.get_mut(k)) {
                    if v < *mn {
                        *mn = v;
                    }
                    if v > *mx {
                        *mx = v;
                    }
                }
            }
            a.push(("min", J::nums(&min)));
            a.push(("max", J::nums(&max)));
        }
        self.accessors.push(J::O(a));
        self.accessors.len() - 1
    }
    fn acc_idx(&mut self, idx: &[u32], wide: bool) -> usize {
        let bytes: Vec<u8> = if wide {
            idx.iter().flat_map(|v| v.to_le_bytes()).collect()
        } else {
            idx.iter().flat_map(|v| u16::try_from(*v).unwrap_or(u16::MAX).to_le_bytes()).collect()
        };
        let view = self.push_view(&bytes, 34963);
        self.accessors.push(J::O(vec![
            ("bufferView", J::N(view as f64)),
            ("componentType", J::N(if wide { 5125.0 } else { 5123.0 })),
            ("count", J::N(idx.len() as f64)),
            ("type", J::s("SCALAR")),
        ]));
        self.accessors.len() - 1
    }
    fn texture(&mut self, id: &str) -> Option<usize> {
        if let Some(t) = self.tex_of.get(id) {
            return *t;
        }
        let mut ti = None;
        if let Some(im) = self.model.images.get(id).filter(|im| matches!(im.mime.as_str(), "image/png" | "image/jpeg" | "image/webp")) {
            if self.samplers.is_empty() {
                self.samplers.push(J::O(vec![
                    ("magFilter", J::N(9729.0)),
                    ("minFilter", J::N(9987.0)),
                    ("wrapS", J::N(10497.0)),
                    ("wrapT", J::N(10497.0)),
                ]));
            }
            let name = if im.name.is_empty() { id.to_string() } else { im.name.clone() };
            let bv = self.push_view(&base64_node(&im.data), 0);
            self.images.push(J::O(vec![("name", J::S(name)), ("mimeType", J::S(im.mime.clone())), ("bufferView", J::N(bv as f64))]));
            let src = (self.images.len() - 1) as f64;
            if im.mime == "image/webp" {
                if !self.ext_used.contains(&"EXT_texture_webp") {
                    self.ext_used.push("EXT_texture_webp");
                }
                self.textures.push(J::O(vec![
                    ("sampler", J::N(0.0)),
                    ("extensions", J::O(vec![("EXT_texture_webp", J::O(vec![("source", J::N(src))]))])),
                ]));
            } else {
                self.textures.push(J::O(vec![("sampler", J::N(0.0)), ("source", J::N(src))]));
            }
            ti = Some(self.textures.len() - 1);
            self.report.textures += 1;
        }
        self.tex_of.insert(id.to_string(), ti);
        ti
    }
    fn material(&mut self, paint: Option<&str>) -> usize {
        let k = paint.unwrap_or("").to_string();
        if let Some(i) = self.mat_of.get(&k) {
            return *i;
        }
        let mut pbr = vec![("metallicFactor", J::N(0.0)), ("roughnessFactor", J::N(0.9))];
        let mut name = "Default".to_string();
        let factor = |p: &str| {
            let c = hex_to_linear(p);
            J::nums(&[c[0], c[1], c[2], 1.0])
        };
        if let Some(p) = paint.filter(|p| !p.is_empty()) {
            if is_image_paint(p) {
                let id = image_id(p);
                if let Some(ti) = self.texture(&id) {
                    pbr.push(("baseColorTexture", J::O(vec![("index", J::N(ti as f64))])));
                    let nm = self
                        .model
                        .images
                        .get(id.as_str())
                        .map(|im| im.name.clone())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| id.clone());
                    name = format!("Texture {nm}");
                } else {
                    pbr.push(("baseColorFactor", factor(p)));
                    name = format!("Colour {}", paint_hex(p));
                }
            } else {
                pbr.push(("baseColorFactor", factor(p)));
                name = if is_material_paint(p) { format!("Material {}", p.get(4..).unwrap_or("")) } else { format!("Colour {p}") };
            }
        }
        self.materials.push(J::O(vec![("name", J::S(name)), ("pbrMetallicRoughness", J::O(pbr)), ("doubleSided", J::B(true))]));
        let i = self.materials.len() - 1;
        self.mat_of.insert(k, i);
        self.report.materials += 1;
        i
    }
    fn primitive(&mut self, b: &Bucket, paint: Option<&str>) -> J {
        let n = b.pos.len() / 3;
        let f32s = |v: &[f64]| v.iter().map(|x| f32_of(*x)).collect::<Vec<f32>>();
        let mut attributes = vec![
            ("POSITION", J::N(self.acc_f32(&f32s(&b.pos), 3, "VEC3", true) as f64)),
            ("NORMAL", J::N(self.acc_f32(&f32s(&b.nor), 3, "VEC3", false) as f64)),
        ];
        if let Some(u) = b.uv.as_ref().filter(|u| u.len() == n * 2) {
            attributes.push(("TEXCOORD_0", J::N(self.acc_f32(&f32s(u), 2, "VEC2", false) as f64)));
        }
        if let Some(u) = b.uv1.as_ref().filter(|u| u.len() == n * 2) {
            attributes.push(("TEXCOORD_1", J::N(self.acc_f32(&f32s(u), 2, "VEC2", false) as f64)));
        }
        if let Some(c) = b.col.as_ref().filter(|c| c.len() == n * 4) {
            attributes.push(("COLOR_0", J::N(self.acc_f32(&f32s(c), 4, "VEC4", false) as f64)));
        }
        self.report.triangles += b.idx.len() / 3;
        let indices = self.acc_idx(&b.idx, n > 65535);
        let material = self.material(paint);
        J::O(vec![
            ("attributes", J::O(attributes)),
            ("indices", J::N(indices as f64)),
            ("material", J::N(material as f64)),
            ("mode", J::N(4.0)),
        ])
    }
    fn mesh_for(&mut self, def: &Def, dflt: Option<&str>) -> Res<Option<usize>> {
        let key = format!("{}|{}", def.id, dflt.unwrap_or(""));
        if let Some(m) = self.mesh_of.get(&key) {
            return Ok(*m);
        }
        let mut by_paint: Vec<(Option<String>, Bucket)> = Vec::new();
        let mut slot = |paint: &Option<String>, by: &mut Vec<(Option<String>, Bucket)>| -> usize {
            let k = paint.clone().unwrap_or_default();
            match by.iter().position(|(p, _)| p.clone().unwrap_or_default() == k) {
                Some(i) => i,
                None => {
                    by.push((paint.clone(), Bucket::default()));
                    by.len() - 1
                }
            }
        };
        let dflt_s = dflt.filter(|s| !s.is_empty());
        if let Some(m) = &def.mesh {
            let tr = m.triangulate(false);
            let n = m.corner_normals(false);
            let uv = m.attr_array("uv");
            let uv1 = m.attr_array("uv.1");
            let col = m.attr_array("color");
            let at = |a: &[f64], h: usize, k: usize| a.get(h * 2 + k).copied().unwrap_or(f64::NAN);
            for (k, hs) in tr.tri.as_chunks::<3>().0.iter().enumerate() {
                let f = tr.face.get(k).copied().unwrap_or(0);
                let paint = m.face_paint(f).filter(|s| !s.is_empty()).or_else(|| dflt_s.map(str::to_string));
                let bi = slot(&paint, &mut by_paint);
                let img = paint.as_deref().is_some_and(is_image_paint);
                for &h in hs {
                    let hu = usize::try_from(h).unwrap_or(0);
                    let p = m.pos(m.half_edge_vertex(h));
                    let u1 = uv1.map(|a| [at(a, hu, 0), at(a, hu, 1)]);
                    let u = match uv {
                        Some(a) => Some([at(a, hu, 0), at(a, hu, 1)]),
                        None if img => paint.as_deref().map(|pp| image_uv(pp, p)).transpose()?,
                        None => u1,
                    };
                    let nn = [
                        n.get(hu * 3).map_or(f64::NAN, |x| f64::from(*x)),
                        n.get(hu * 3 + 1).map_or(f64::NAN, |x| f64::from(*x)),
                        n.get(hu * 3 + 2).map_or(f64::NAN, |x| f64::from(*x)),
                    ];
                    let c = col.map(|a| {
                        let mut o = [0.0; 4];
                        corner_color(a, hu, &mut o);
                        o
                    });
                    if let Some((_, b)) = by_paint.get_mut(bi) {
                        b.corner(p, nn, u, u1, c);
                    }
                }
            }
        } else {
            let smooth = smooth_normals(def);
            for (fid, f) in def.faces.iter() {
                let n = face_normal(def, f);
                if !js::truthy(len(n)) {
                    continue;
                }
                let paint = f.color.clone().filter(|s| !s.is_empty()).or_else(|| dflt_s.map(str::to_string));
                let img = paint.as_deref().is_some_and(is_image_paint);
                let bi = slot(&paint, &mut by_paint);
                for tr in face_tris(def, f) {
                    let ps = [def.v(tr[0]), def.v(tr[1]), def.v(tr[2])];
                    if !js::truthy(len(cross(sub(ps[1], ps[0]), sub(ps[2], ps[0]))))
                        || len(cross(sub(ps[1], ps[0]), sub(ps[2], ps[0]))) <= 1e-18
                    {
                        continue;
                    }
                    for (q, v) in tr.iter().enumerate() {
                        let mut k = js::num_str(fid);
                        k.push('|');
                        js::push_num(&mut k, *v);
                        let nn = smooth.get(&k).copied().unwrap_or(n);
                        let u = if img { paint.as_deref().map(|pp| image_uv(pp, ps[q])).transpose()? } else { None };
                        if let Some((_, b)) = by_paint.get_mut(bi) {
                            b.corner(ps[q], nn, u, None, None);
                        }
                    }
                }
            }
        }
        let mut prims = Vec::new();
        for (paint, b) in &by_paint {
            if !b.idx.is_empty() {
                prims.push(self.primitive(b, paint.as_deref()));
            }
        }
        if prims.is_empty() {
            self.mesh_of.insert(key, None);
            return Ok(None);
        }
        let name = if def.name.is_empty() { "Mesh".to_string() } else { def.name.clone() };
        self.meshes.push(J::O(vec![("name", J::S(name)), ("primitives", J::A(prims))]));
        self.report.meshes += 1;
        let i = self.meshes.len() - 1;
        self.mesh_of.insert(key, Some(i));
        Ok(Some(i))
    }
    fn node_for(&mut self, def: &Def, m: Option<&M4>, name: String, depth: u32, dflt: Option<&str>) -> Res<usize> {
        let name = if name.is_empty() { if def.name.is_empty() { "Node".to_string() } else { def.name.clone() } } else { name };
        let matrix = m.filter(|m| !is_ident_m(m)).map(|m| m.map(|v| if v.abs() < 1e-15 { 0.0 } else { v }));
        self.nodes.push(Node { name, matrix, ..Node::default() });
        let i = self.nodes.len() - 1;
        let mesh = self.mesh_for(def, dflt)?;
        if let Some(n) = self.nodes.get_mut(i) {
            n.mesh = mesh;
        }
        if depth < 64 {
            let mut kids = Vec::new();
            let members = set_members(self.model, def);
            for (iid, inst) in def.insts.iter() {
                let left_out = |w: &Self| {
                    members.contains(&iid)
                        && (w.opts.game_set == Some(false)
                            || (w.opts.game_set.is_none() && inst.tag.as_deref().is_some_and(|t| !t.is_empty() && w.off.contains(t))))
                };
                if inst.hidden || left_out(self) {
                    continue;
                }
                if self.nodes.len() >= MAX_NODES {
                    break;
                }
                let model = self.model;
                if let Some(d) = model.defs.get(&inst.def) {
                    let nm = inst.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| d.name.clone());
                    let c = inst.color.as_deref().filter(|s| !s.is_empty()).or(dflt);
                    kids.push(self.node_for(d, Some(&inst.m), nm, depth + 1, c)?);
                }
            }
            if let Some(n) = self.nodes.get_mut(i) {
                n.children = kids;
            }
        }
        Ok(i)
    }
}

/// `exportGltf(model, { lights, cameras, gameSet })` → the .glb bytes and the report. Errs where the JavaScript throws (an image
/// paint without its placement numbers).
pub fn export_gltf(model: &Model, opts: &GltfOpts) -> Res<GltfOut> {
    let mut w = W {
        model,
        opts: *opts,
        report: GltfReport::default(),
        nodes: Vec::new(),
        meshes: Vec::new(),
        materials: Vec::new(),
        textures: Vec::new(),
        images: Vec::new(),
        samplers: Vec::new(),
        accessors: Vec::new(),
        views: Vec::new(),
        ext_used: Vec::new(),
        bin: Vec::new(),
        tex_of: HashMap::new(),
        mat_of: HashMap::new(),
        mesh_of: HashMap::new(),
        off: model.hidden_tags(),
    };
    w.nodes.push(Node { name: "ModelCraft (Z up → Y up)".into(), matrix: Some(Z2Y), ..Node::default() });
    if let Some(root) = model.root() {
        let nm = if root.name.is_empty() { "Model".to_string() } else { root.name.clone() };
        let top = w.node_for(root, None, nm, 0, None)?;
        w.nodes[0].children.push(top);
    }
    // ---- lamps
    let mut ext_lights: Option<Vec<J>> = None;
    if opts.lights && !model.lights.is_empty() {
        let mut list = Vec::new();
        for l in model.lights.values() {
            if !l.on {
                w.skip(t("gltf.note.lamp_off", &[]));
                continue;
            }
            if l.kind == "area" {
                w.skip(t("gltf.note.area_lamp", &[]));
                continue;
            }
            let spot = l.kind == "spot";
            let name = if l.name.is_empty() { if spot { "Spot" } else { "Lamp" }.to_string() } else { l.name.clone() };
            let c = hex_to_linear(&l.color);
            let mut light = vec![
                ("name", J::S(name.clone())),
                ("type", J::s(if spot { "spot" } else { "point" })),
                ("color", J::nums(&c)),
                ("intensity", J::N(l.lumens / (4.0 * std::f64::consts::PI))),
            ];
            if spot {
                light.push((
                    "spot",
                    J::O(vec![
                        ("innerConeAngle", J::N(0.0)),
                        ("outerConeAngle", J::N((std::f64::consts::PI / 2.0).min((l.angle * std::f64::consts::PI) / 360.0))),
                    ]),
                ));
            }
            list.push(J::O(light));
            w.nodes.push(Node { name, matrix: Some(aim(l.p, l.dir)), light: Some(list.len() - 1), ..Node::default() });
            let i = w.nodes.len() - 1;
            w.nodes[0].children.push(i);
            w.report.lights += 1;
        }
        if !list.is_empty() {
            w.ext_used.push("KHR_lights_punctual");
            ext_lights = Some(list);
        }
    }
    // ---- scenes as cameras
    let mut cams: Vec<J> = Vec::new();
    if opts.cameras {
        for s in &model.scenes {
            let d = sub(s.target, s.eye);
            if len(d) <= 1e-9 || len(d).is_nan() {
                continue;
            }
            let cam = if s.persp {
                J::O(vec![
                    ("name", J::S(s.name.clone())),
                    ("type", J::s("perspective")),
                    ("perspective", J::O(vec![("yfov", J::N((s.fov * std::f64::consts::PI) / 180.0)), ("znear", J::N(0.05))])),
                ])
            } else {
                J::O(vec![
                    ("name", J::S(s.name.clone())),
                    ("type", J::s("orthographic")),
                    (
                        "orthographic",
                        J::O(vec![
                            ("xmag", J::N(s.height / 2.0)),
                            ("ymag", J::N(s.height / 2.0)),
                            ("znear", J::N(0.05)),
                            ("zfar", J::N(1e5)),
                        ]),
                    ),
                ])
            };
            cams.push(cam);
            w.nodes.push(Node { name: s.name.clone(), matrix: Some(aim(s.eye, d)), camera: Some(cams.len() - 1), ..Node::default() });
            let i = w.nodes.len() - 1;
            w.nodes[0].children.push(i);
            w.report.cameras += 1;
        }
    }

    // ---- the document
    let nodes: Vec<J> = w
        .nodes
        .iter()
        .enumerate()
        .map(|(ni, n)| {
            let mut f = vec![("name", J::S(n.name.clone()))];
            if let Some(m) = &n.matrix {
                f.push(("matrix", J::nums(m)));
            }
            if let Some(m) = n.mesh {
                f.push(("mesh", J::N(m as f64)));
            }
            if !n.children.is_empty() || ni == 0 {
                f.push(("children", J::ints(&n.children)));
            }
            if let Some(l) = n.light {
                f.push(("extensions", J::O(vec![("KHR_lights_punctual", J::O(vec![("light", J::N(l as f64))]))])));
            }
            if let Some(c) = n.camera {
                f.push(("camera", J::N(c as f64)));
            }
            J::O(f)
        })
        .collect();
    let byte_length = w.bin.len();
    let mut doc: Vec<(&'static str, J)> = vec![
        ("asset", J::O(vec![("version", J::s("2.0")), ("generator", J::s("ModelCraft"))])),
        ("scene", J::N(0.0)),
        ("scenes", J::A(vec![J::O(vec![("name", J::s("Model")), ("nodes", J::A(vec![J::N(0.0)]))])])),
        ("nodes", J::A(nodes)),
    ];
    fn put(doc: &mut Vec<(&'static str, J)>, k: &'static str, v: Vec<J>) {
        if !v.is_empty() {
            doc.push((k, J::A(v)));
        }
    }
    put(&mut doc, "meshes", std::mem::take(&mut w.meshes));
    put(&mut doc, "materials", std::mem::take(&mut w.materials));
    put(&mut doc, "textures", std::mem::take(&mut w.textures));
    put(&mut doc, "images", std::mem::take(&mut w.images));
    put(&mut doc, "samplers", std::mem::take(&mut w.samplers));
    if byte_length > 0 {
        put(&mut doc, "accessors", std::mem::take(&mut w.accessors));
        put(&mut doc, "bufferViews", std::mem::take(&mut w.views));
        doc.push(("buffers", J::A(vec![J::O(vec![("byteLength", J::N(byte_length as f64))])])));
    }
    put(&mut doc, "cameras", cams);
    put(&mut doc, "extensionsUsed", w.ext_used.iter().map(|s| J::s(s)).collect());
    if let Some(l) = ext_lights {
        doc.push(("extensions", J::O(vec![("KHR_lights_punctual", J::O(vec![("lights", J::A(l))]))])));
    }
    let mut json = String::new();
    J::O(doc).write(&mut json);
    let json = json.into_bytes();
    let jpad = (4 - json.len() % 4) % 4;
    let jlen = json.len() + jpad;
    let bin_pad = (4 - byte_length % 4) % 4;
    let bin_len = byte_length + bin_pad;
    let total = 12 + 8 + jlen + if byte_length > 0 { 8 + bin_len } else { 0 };
    let u = |x: usize| u32::try_from(x).unwrap_or(u32::MAX).to_le_bytes();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6c67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&u(total));
    out.extend_from_slice(&u(jlen));
    out.extend_from_slice(&0x4e4f_534au32.to_le_bytes());
    out.extend_from_slice(&json);
    out.resize(out.len() + jpad, 0x20);
    if byte_length > 0 {
        out.extend_from_slice(&u(bin_len));
        out.extend_from_slice(&0x004e_4942u32.to_le_bytes());
        out.extend_from_slice(&w.bin);
        out.resize(total, 0);
    }
    Ok(GltfOut { bytes: out, report: w.report })
}
