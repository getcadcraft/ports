//! io/ply.js: PLY meshes with colour, both ways (0.7 XF.3), from the published format (Greg Turk, "The PLY Polygon File
//! Format", 1994): a text header naming elements and their properties, then the elements in ASCII, binary little-endian
//! or binary big-endian. Untrusted input: every count and index is checked, and sizes are capped as the JavaScript caps
//! them.
//!
//! PLY says nothing about units or axes: coordinates come in and go out as they are (metres, Z up). Colours: 0–255
//! bytes or 0–1 floats are read as sRGB; the mesh keeps them exact in its `color` layer (linear RGBA) and each face is
//! painted the nearest of at most 4,096 colours (12-bit) so it shows now.

use std::collections::BTreeSet;

use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::mesh_paint::paint_from_linear;
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh};
use cc_m3d::vec::IDENT;
use serde_json::{Map, Value};

use crate::i18n::{err, err_with, t};
use crate::meshimp::{Corner, mark_sharp, srgb_to_lin, world_faces};
use crate::meshup::{to_y, zy};
use crate::num::{number, to_i32};
use crate::obj::Imported;
use crate::util::{skip, slice16};
use crate::{Error, Res};

/// Most vertices, faces or list entries (`MAX`).
const MAX: usize = 20_000_000;

fn fail(why: &str) -> Error {
    err_with("ply.bad", &[("why", why)])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ty {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}
impl Ty {
    fn of(name: &str) -> Option<Ty> {
        Some(match name {
            "char" | "int8" => Ty::I8,
            "uchar" | "uint8" => Ty::U8,
            "short" | "int16" => Ty::I16,
            "ushort" | "uint16" => Ty::U16,
            "int" | "int32" => Ty::I32,
            "uint" | "uint32" => Ty::U32,
            "float" | "float32" => Ty::F32,
            "double" | "float64" => Ty::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Ty::I8 | Ty::U8 => 1,
            Ty::I16 | Ty::U16 => 2,
            Ty::I32 | Ty::U32 | Ty::F32 => 4,
            Ty::F64 => 8,
        }
    }
}

#[derive(Clone, Debug)]
struct Prop {
    name: String,
    list: bool,
    /// the count type of a list
    count: Ty,
    ty: Ty,
    ty_name: String,
}
struct Element {
    name: String,
    count: usize,
    props: Vec<Prop>,
}

/// What `readPly` returns.
#[derive(Clone, Debug, Default)]
pub struct Ply {
    pub vertices: usize,
    pub faces: usize,
    pub positions: Option<Vec<f64>>,
    pub normals: Option<Vec<f32>>,
    /// RGBA, linear
    pub colors: Option<Vec<f32>>,
    pub uvs: Option<Vec<f32>>,
    /// CSR: face `i` is `face_index[face_start[i]..face_start[i + 1]]`
    pub face_start: Option<Vec<i32>>,
    pub face_index: Option<Vec<i32>>,
    /// RGBA, linear
    pub face_colors: Option<Vec<f32>>,
    pub comments: Vec<String>,
    pub notes: Map<String, Value>,
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
    ascii: bool,
    little: bool,
}
impl Reader<'_> {
    /// ASCII: the next token as a number (`tok`).
    fn tok(&mut self) -> Res<f64> {
        let ws = |c: u8| c == 0x20 || c == 0x0a || c == 0x0d || c == 0x09;
        while self.b.get(self.pos).is_some_and(|c| ws(*c)) {
            self.pos += 1;
        }
        let s0 = self.pos;
        while self.b.get(self.pos).is_some_and(|c| !ws(*c)) {
            self.pos += 1;
        }
        if s0 == self.pos {
            return Err(fail(&t("ply.why.short", &[])));
        }
        let s: String = self.b.get(s0..self.pos).unwrap_or(&[]).iter().map(|c| char::from(*c)).collect();
        let v = number(&s);
        if !v.is_finite() {
            return Err(fail(&t("ply.why.number", &[])));
        }
        Ok(v)
    }
    /// `read(type)`.
    fn read(&mut self, ty: Ty) -> Res<f64> {
        if self.ascii {
            return self.tok();
        }
        let n = ty.size();
        let Some(s) = self.b.get(self.pos..self.pos + n) else { return Err(fail(&t("ply.why.short", &[]))) };
        self.pos += n;
        let mut a = [0u8; 8];
        a[..n].copy_from_slice(s);
        if !self.little {
            a[..n].reverse();
        }
        let le = a;
        Ok(match ty {
            Ty::I8 => f64::from(i8::from_le_bytes([le[0]])),
            Ty::U8 => f64::from(le[0]),
            Ty::I16 => f64::from(i16::from_le_bytes([le[0], le[1]])),
            Ty::U16 => f64::from(u16::from_le_bytes([le[0], le[1]])),
            Ty::I32 => f64::from(i32::from_le_bytes([le[0], le[1], le[2], le[3]])),
            Ty::U32 => f64::from(u32::from_le_bytes([le[0], le[1], le[2], le[3]])),
            Ty::F32 => f64::from(f32::from_le_bytes([le[0], le[1], le[2], le[3]])),
            Ty::F64 => f64::from_le_bytes(le),
        })
    }
}

fn clamp01(x: f64) -> f64 {
    js::min(1.0, js::max(0.0, x))
}

/// `readPly(bytes)`.
pub fn read_ply(b: &[u8]) -> Res<Ply> {
    if !(b.len() >= 4 && b[0] == 0x70 && b[1] == 0x6c && b[2] == 0x79 && (b[3] == 0x0a || b[3] == 0x0d)) {
        return Err(err("ply.not_ply"));
    }
    // header: text lines up to end_header
    let mut pos = 0usize;
    let mut lines: Vec<String> = Vec::new();
    loop {
        let mut e = pos;
        while e < b.len() && b[e] != 0x0a {
            e += 1;
        }
        if e >= b.len() || lines.len() > 10000 {
            return Err(fail(&t("ply.why.header", &[])));
        }
        let raw: String = b[pos..e].iter().map(|c| char::from(*c)).collect();
        pos = e + 1;
        let s = js::trim(raw.strip_suffix('\r').unwrap_or(&raw)).to_string();
        let end = s == "end_header";
        lines.push(s);
        if end {
            break;
        }
    }
    let mut format: Option<String> = None;
    let mut elements: Vec<Element> = Vec::new();
    let mut comments: Vec<String> = Vec::new();
    for s in lines.iter().skip(1) {
        let w: Vec<&str> = split_ws(s);
        let w0 = w.first().copied().unwrap_or("");
        let wi = |i: usize| w.get(i).copied();
        if w0 == "format" {
            format = Some(wi(1).unwrap_or("undefined").to_string());
        } else if w0 == "comment" || w0 == "obj_info" {
            let skip_n = w0.chars().count() + 1;
            let rest: String = s.chars().skip(skip_n).collect();
            comments.push(slice16(&rest, 300));
        } else if w0 == "element" {
            let count = number(wi(2).unwrap_or("undefined"));
            if !(js::is_integer(count) && count >= 0.0 && count <= MAX as f64) {
                return Err(fail(&t("ply.why.count", &[])));
            }
            elements.push(Element { name: wi(1).unwrap_or("undefined").to_string(), count: count as usize, props: Vec::new() });
        } else if w0 == "property" {
            let Some(el) = elements.last_mut() else { return Err(fail(&t("ply.why.header", &[]))) };
            if wi(1) == Some("list") {
                let (a, bb) = (Ty::of(wi(2).unwrap_or("undefined")), Ty::of(wi(3).unwrap_or("undefined")));
                let (Some(a), Some(bb)) = (a, bb) else {
                    let ty = format!("{} {}", wi(2).unwrap_or("undefined"), wi(3).unwrap_or("undefined"));
                    return Err(fail(&t("ply.why.type", &[("type", &ty)])));
                };
                el.props.push(Prop {
                    name: wi(4).unwrap_or("undefined").to_string(),
                    list: true,
                    count: a,
                    ty: bb,
                    ty_name: wi(3).unwrap_or("").to_string(),
                });
            } else {
                let Some(ty) = Ty::of(wi(1).unwrap_or("undefined")) else {
                    return Err(fail(&t("ply.why.type", &[("type", wi(1).unwrap_or("undefined"))])));
                };
                el.props.push(Prop {
                    name: wi(2).unwrap_or("undefined").to_string(),
                    list: false,
                    count: ty,
                    ty,
                    ty_name: wi(1).unwrap_or("").to_string(),
                });
            }
        }
    }
    let fmt = format.clone().unwrap_or_else(|| "null".to_string());
    if !["ascii", "binary_little_endian", "binary_big_endian"].contains(&fmt.as_str()) {
        return Err(fail(&t("ply.why.format", &[("format", &slice16(&fmt, 30))])));
    }
    let mut rd = Reader { b, pos, ascii: fmt == "ascii", little: fmt == "binary_little_endian" };
    let mut out = Ply { comments, ..Ply::default() };
    for el in &elements {
        let names: Vec<&str> = el.props.iter().map(|p| p.name.as_str()).collect();
        let has = |ns: &[&str]| ns.iter().all(|x| names.contains(x));
        if el.name == "vertex" {
            let n = el.count;
            out.vertices = n;
            let mut positions: Vec<f64> = Vec::with_capacity(n.min(1 << 16) * 3);
            let mut nrm: Option<Vec<f32>> = has(&["nx", "ny", "nz"]).then(Vec::new);
            let find = |c: &[&str]| el.props.iter().map(|p| p.name.as_str()).find(|x| c.contains(x));
            let cr = find(&["red", "r", "diffuse_red"]);
            let cg = find(&["green", "g", "diffuse_green"]);
            let cb = find(&["blue", "b", "diffuse_blue"]);
            let ca = find(&["alpha", "a"]);
            let colour = cr.is_some() && cg.is_some() && cb.is_some();
            let mut col: Option<Vec<f32>> = colour.then(Vec::new);
            let us = find(&["s", "u", "texture_u", "texture_s"]);
            let vs = find(&["t", "v", "texture_v", "texture_t"]);
            let mut uvs: Option<Vec<f32>> = (us.is_some() && vs.is_some()).then(Vec::new);
            let scale_of = |p: Option<&str>| -> f64 {
                let Some(p) = p else { return 1.0 };
                match el.props.iter().find(|q| q.name == p).map(|q| q.ty_name.as_str()) {
                    Some("uchar" | "uint8" | "char" | "int8") => 1.0 / 255.0,
                    Some("ushort" | "uint16") => 1.0 / 65535.0,
                    _ => 1.0,
                }
            };
            let (sr, sg, sb, sa) = (scale_of(cr), scale_of(cg), scale_of(cb), scale_of(ca));
            for _ in 0..n {
                let mut x = [0.0f64; 3];
                let mut nv = [0.0f32; 3];
                let mut cv = [0.0f32, 0.0, 0.0, 1.0];
                let mut uv = [0.0f32; 2];
                for p in &el.props {
                    if p.list {
                        let c = rd.read(p.count)?;
                        if !(0.0..=1000.0).contains(&c) {
                            return Err(fail(&t("ply.why.count", &[])));
                        }
                        for _ in 0..(c as usize) {
                            rd.read(p.ty)?;
                        }
                        continue;
                    }
                    let v = rd.read(p.ty)?;
                    let nm = p.name.as_str();
                    match nm {
                        "x" => x[0] = v,
                        "y" => x[1] = v,
                        "z" => x[2] = v,
                        "nx" if nrm.is_some() => nv[0] = v as f32,
                        "ny" if nrm.is_some() => nv[1] = v as f32,
                        "nz" if nrm.is_some() => nv[2] = v as f32,
                        "nx" | "ny" | "nz" => {}
                        _ => {
                            if col.is_some() && Some(nm) == cr {
                                cv[0] = srgb_to_lin(clamp01(v * sr)) as f32;
                            } else if col.is_some() && Some(nm) == cg {
                                cv[1] = srgb_to_lin(clamp01(v * sg)) as f32;
                            } else if col.is_some() && Some(nm) == cb {
                                cv[2] = srgb_to_lin(clamp01(v * sb)) as f32;
                            } else if col.is_some() && Some(nm) == ca {
                                cv[3] = clamp01(v * sa) as f32;
                            } else if uvs.is_some() && Some(nm) == us {
                                uv[0] = v as f32;
                            } else if uvs.is_some() && Some(nm) == vs {
                                uv[1] = v as f32;
                            }
                        }
                    }
                }
                positions.extend_from_slice(&x);
                if let Some(a) = nrm.as_mut() {
                    a.extend_from_slice(&nv);
                }
                if let Some(a) = col.as_mut() {
                    a.extend_from_slice(&cv);
                }
                if let Some(a) = uvs.as_mut() {
                    a.extend_from_slice(&uv);
                }
                if !(x[0].abs() < 1e7 && x[1].abs() < 1e7 && x[2].abs() < 1e7) {
                    return Err(fail(&t("ply.why.number", &[])));
                }
            }
            out.positions = Some(positions);
            out.normals = nrm;
            out.colors = col;
            out.uvs = uvs;
        } else if el.name == "face" {
            let n = el.count;
            out.faces = n;
            let mut start: Vec<i32> = Vec::with_capacity(n.min(1 << 16) + 1);
            let mut idx: Vec<i32> = Vec::new();
            let mut cap = MAX.min(16usize.max(n * 3));
            let lp = el
                .props
                .iter()
                .position(|p| p.list && (p.name == "vertex_indices" || p.name == "vertex_index"))
                .or_else(|| el.props.iter().position(|p| p.list));
            let Some(lp) = lp else { return Err(fail(&t("ply.why.no_indices", &[]))) };
            let fprop = |c: &[&str]| el.props.iter().position(|p| !p.list && c.contains(&p.name.as_str()));
            let (fr, fg, fb) = (fprop(&["red", "r"]), fprop(&["green", "g"]), fprop(&["blue", "b"]));
            let fcol = fr.is_some() && fg.is_some() && fb.is_some();
            let mut fcols: Vec<f32> = Vec::new();
            let fscale = if fr.is_some_and(|i| matches!(el.props[i].ty_name.as_str(), "uchar" | "uint8")) { 1.0 / 255.0 } else { 1.0 };
            for _ in 0..n {
                start.push(i32::try_from(idx.len()).unwrap_or(i32::MAX));
                let mut cv = [0.0f32, 0.0, 0.0, 1.0];
                for (pi, p) in el.props.iter().enumerate() {
                    if p.list {
                        let c = rd.read(p.count)?;
                        if !(0.0..=100_000.0).contains(&c) {
                            return Err(fail(&t("ply.why.count", &[])));
                        }
                        for _ in 0..(c as usize) {
                            let v = rd.read(p.ty)?;
                            if pi != lp {
                                continue;
                            }
                            if idx.len() >= cap {
                                if cap >= MAX * 4 {
                                    return Err(fail(&t("ply.why.count", &[])));
                                }
                                cap *= 2;
                            }
                            idx.push(to_i32(v));
                        }
                        continue;
                    }
                    let v = rd.read(p.ty)?;
                    if fcol && Some(pi) == fr {
                        cv[0] = srgb_to_lin(clamp01(v * fscale)) as f32;
                    } else if fcol && Some(pi) == fg {
                        cv[1] = srgb_to_lin(clamp01(v * fscale)) as f32;
                    } else if fcol && Some(pi) == fb {
                        cv[2] = srgb_to_lin(clamp01(v * fscale)) as f32;
                    }
                }
                if fcol {
                    fcols.extend_from_slice(&cv);
                }
            }
            start.push(i32::try_from(idx.len()).unwrap_or(i32::MAX));
            out.face_start = Some(start);
            out.face_index = Some(idx);
            out.face_colors = fcol.then_some(fcols);
        } else {
            // another element: read past it
            let key = t("ply.note.element", &[("name", &slice16(&el.name, 40))]);
            out.notes.insert(key, Value::from(el.count as f64));
            for _ in 0..el.count {
                for p in &el.props {
                    if p.list {
                        let c = rd.read(p.count)?;
                        if !(0.0..=100_000.0).contains(&c) {
                            return Err(fail(&t("ply.why.count", &[])));
                        }
                        for _ in 0..(c as usize) {
                            rd.read(p.ty)?;
                        }
                    } else {
                        rd.read(p.ty)?;
                    }
                }
            }
        }
    }
    if out.positions.is_none() {
        return Err(fail(&t("ply.why.no_vertices", &[])));
    }
    if let Some(fi) = &out.face_index {
        if fi.iter().any(|i| *i < 0 || (*i as usize) >= out.vertices) {
            return Err(fail(&t("ply.why.index", &[])));
        }
    }
    Ok(out)
}

/// `s.split(/\s+/)` of an already trimmed string (an empty string gives one empty word).
fn split_ws(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_ws = false;
    let mut ws_from = 0usize;
    for (i, c) in s.char_indices() {
        if js::is_ws(c) {
            if !in_ws {
                ws_from = i;
                in_ws = true;
            }
        } else if in_ws {
            out.push(s.get(start..ws_from).unwrap_or(""));
            start = i;
            in_ws = false;
        }
    }
    out.push(s.get(start..).unwrap_or(""));
    out
}

/// `importPly(model, ply, name)` → the group (not placed) and the report `{faces, vertices, colours, points, skipped}`.
pub fn import_ply(model: &mut Model, ply: &Ply, name: &str) -> Imported {
    let mut skipped = ply.notes.clone();
    let top = model.new_def("group", Some(&slice16(if name.is_empty() { "PLY import" } else { name }, 120)));
    let mut report = Map::new();
    let finish = |mut report: Map<String, Value>, faces: f64, vertices: f64, colours: f64, points: f64, skipped: Map<String, Value>| {
        report.insert("faces".into(), Value::from(faces));
        report.insert("vertices".into(), Value::from(vertices));
        report.insert("colours".into(), Value::from(colours));
        report.insert("points".into(), Value::from(points));
        report.insert("skipped".into(), Value::Object(skipped));
        report
    };
    let (Some(fstart), Some(findex), Some(positions)) = (&ply.face_start, &ply.face_index, &ply.positions) else {
        skip_set(&mut skipped, &t("ply.note.points", &[]), ply.vertices as f64);
        return Imported { def: top, report: finish(report, 0.0, 0.0, 0.0, ply.vertices as f64, skipped), units: None };
    };
    if ply.faces == 0 {
        skip_set(&mut skipped, &t("ply.note.points", &[]), ply.vertices as f64);
        return Imported { def: top, report: finish(report, 0.0, 0.0, 0.0, ply.vertices as f64, skipped), units: None };
    }
    let nf = ply.faces;
    let fcnt = |i: usize| -> i32 { fstart.get(i + 1).copied().unwrap_or(0).wrapping_sub(fstart.get(i).copied().unwrap_or(0)) };
    let mut keep: Vec<usize> = Vec::new();
    let mut fck: Vec<i32> = Vec::new();
    let mut fik: Vec<i32> = Vec::new();
    for i in 0..nf {
        let c = fcnt(i);
        if c >= 3 {
            keep.push(i);
            fck.push(c);
            let a = usize::try_from(fstart.get(i).copied().unwrap_or(0)).unwrap_or(0);
            let b = usize::try_from(fstart.get(i + 1).copied().unwrap_or(0)).unwrap_or(0);
            fik.extend_from_slice(findex.get(a..b).unwrap_or(&[]));
        }
    }
    if keep.len() < nf {
        skip_set(&mut skipped, &t("ply.note.small_faces", &[]), (nf - keep.len()) as f64);
    }
    let mut mesh = Mesh::new();
    let Ok(bk) = mesh.bulk(positions, ply.vertices, &fck, &fik) else {
        return Imported { def: top, report: finish(report, 0.0, 0.0, 0.0, 0.0, skipped), units: None };
    };
    if bk.dropped > 0 {
        skip(&mut skipped, &t("ply.note.small_faces", &[]), bk.dropped as f64);
    }
    let nr = ply.normals.is_some() && mesh.add_attr("normal", Domain::Corner, 3, AttrType::F32, 0.0).is_ok();
    let uvl = ply.uvs.is_some() && mesh.add_attr("uv", Domain::Corner, 2, AttrType::F32, 0.0).is_ok();
    let co = (ply.colors.is_some() || ply.face_colors.is_some()) && mesh.add_attr("color", Domain::Corner, 4, AttrType::F32, 0.0).is_ok();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut o = 0usize;
    let f32v = |x: f64| f64::from(x as f32);
    for (k, f) in keep.iter().enumerate() {
        let mf = bk.face_of.get(k).copied().unwrap_or(-1);
        let (mut r, mut g, mut b2, mut n) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for _ in 0..fck[k] {
            let h = bk.corner_of.get(o).copied().unwrap_or(-1);
            let v = usize::try_from(fik.get(o).copied().unwrap_or(0)).unwrap_or(0);
            o += 1;
            if h < 0 {
                continue;
            }
            if nr {
                if let Some(nn) = &ply.normals {
                    let q = |i: usize| f64::from(nn.get(v * 3 + i).copied().unwrap_or(0.0));
                    let (x, y, z) = (q(0), q(1), q(2));
                    let l = js::or(js::hypot3(x, y, z), 1.0);
                    let _ = mesh.set_attr("normal", h, &[f32v(x / l), f32v(y / l), f32v(z / l)]);
                }
            }
            if uvl {
                if let Some(uv) = &ply.uvs {
                    let _ = mesh.set_attr(
                        "uv",
                        h,
                        &[f64::from(uv.get(v * 2).copied().unwrap_or(0.0)), f64::from(uv.get(v * 2 + 1).copied().unwrap_or(0.0))],
                    );
                }
            }
            if co {
                let (src, at): (&[f32], usize) = match &ply.face_colors {
                    Some(fc) => (fc.as_slice(), *f),
                    None => (ply.colors.as_deref().unwrap_or(&[]), v),
                };
                let c = |i: usize| f64::from(src.get(at * 4 + i).copied().unwrap_or(0.0));
                let _ = mesh.set_attr("color", h, &[c(0), c(1), c(2), c(3)]);
                r += c(0);
                g += c(1);
                b2 += c(2);
                n += 1.0;
            }
        }
        if co && mf >= 0 && n > 0.0 {
            let p = paint_from_linear(r / n, g / n, b2 / n);
            if let Ok(pi) = mesh.paint_index(&p) {
                mesh.set_face_mat(mf, pi);
            }
            seen.insert(p);
        }
    }
    let nrm_arr: Option<Vec<f64>> = if nr { mesh.attr_array("normal").map(<[f64]>::to_vec) } else { None };
    mark_sharp(&mut mesh, nrm_arr.as_deref(), None);
    let faces = mesh.face_count() as f64;
    let verts = mesh.vertex_count() as f64;
    let def = model.new_mesh_def(mesh, Some(&slice16(if name.is_empty() { "PLY" } else { name }, 120)));
    if let Some(d) = model.def_mut(&top) {
        cc_m3d::model::place(d, &def, &IDENT);
    }
    Imported { def: top, report: finish(report, faces, verts, seen.len() as f64, 0.0, skipped), units: None }
}

/// `skipped[k] = n`.
fn skip_set(m: &mut Map<String, Value>, k: &str, n: f64) {
    m.insert(k.to_string(), Value::from(n));
}

/// What `exportPly` returns.
#[derive(Clone, Debug)]
pub struct PlyOut {
    pub bytes: Vec<u8>,
    pub vertices: usize,
    pub faces: usize,
}

/// `exportPly(model, {up})`: binary little-endian: x y z, nx ny nz, red green blue alpha (uchar), s t (when the model has
/// UVs), faces as `vertex_indices`. `up` (0.16 MW.1142): `y` stands the file on the Y axis.
pub fn export_ply(model: &Model, up: &str) -> PlyOut {
    let y_up = to_y("ply", up);
    let mut verts: Vec<Corner> = Vec::new();
    let mut key_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut any_uv = false;
    world_faces(model, false, &mut |corners0, _path| {
        let corners: Vec<Corner> = if y_up {
            corners0.iter().map(|c| Corner { pos: zy(c.pos), nor: zy(c.nor), col: c.col, uv: c.uv }).collect()
        } else {
            corners0
        };
        let mut ix = Vec::with_capacity(corners.len());
        for c in &corners {
            if c.uv.is_some() {
                any_uv = true;
            }
            let mut k = String::new();
            for (i, x) in c.pos.iter().enumerate() {
                if i > 0 {
                    k.push(',');
                }
                js::push_num(&mut k, *x);
            }
            k.push('|');
            for (i, x) in c.nor.iter().enumerate() {
                if i > 0 {
                    k.push(',');
                }
                k.push_str(&js::to_fixed(*x, 5));
            }
            k.push('|');
            if let Some(cc) = c.col {
                for (i, x) in cc.iter().enumerate() {
                    if i > 0 {
                        k.push(',');
                    }
                    js::push_num(&mut k, *x);
                }
            }
            if let Some(uv) = c.uv {
                k.push('|');
                js::push_num(&mut k, uv[0]);
                k.push(',');
                js::push_num(&mut k, uv[1]);
            }
            let i = *key_of.entry(k).or_insert_with(|| {
                verts.push(c.clone());
                verts.len() - 1
            });
            ix.push(i);
        }
        faces.push(ix);
    });
    let wide = faces.iter().any(|f| f.len() > 255);
    let mut head = vec![
        "ply".to_string(),
        "format binary_little_endian 1.0".into(),
        if y_up { "comment ModelCraft PLY export, meters, Y up" } else { "comment ModelCraft PLY export, meters, Z up" }.into(),
        format!("element vertex {}", verts.len()),
    ];
    for l in [
        "property float x",
        "property float y",
        "property float z",
        "property float nx",
        "property float ny",
        "property float nz",
        "property uchar red",
        "property uchar green",
        "property uchar blue",
        "property uchar alpha",
    ] {
        head.push(l.into());
    }
    if any_uv {
        head.push("property float s".into());
        head.push("property float t".into());
    }
    head.push(format!("element face {}", faces.len()));
    head.push(format!("property list {} int vertex_indices", if wide { "int" } else { "uchar" }));
    head.push("end_header".into());
    head.push(String::new());
    let mut out: Vec<u8> = head.join("\n").into_bytes();
    let f4 = |out: &mut Vec<u8>, x: f64| out.extend_from_slice(&(x as f32).to_le_bytes());
    for v in &verts {
        for x in v.pos {
            f4(&mut out, x);
        }
        for x in v.nor {
            f4(&mut out, x);
        }
        let col = v.col.unwrap_or([204.0, 204.0, 204.0]);
        for c in col {
            // a Uint8Array slot: ToUint8 of the number
            out.push(to_u8(c));
        }
        out.push(255);
        if any_uv {
            let uv = v.uv.unwrap_or([0.0, 0.0]);
            f4(&mut out, uv[0]);
            f4(&mut out, uv[1]);
        }
    }
    for f in &faces {
        if wide {
            out.extend_from_slice(&i32::try_from(f.len()).unwrap_or(i32::MAX).to_le_bytes());
        } else {
            out.push(u8::try_from(f.len()).unwrap_or(255));
        }
        for v in f {
            out.extend_from_slice(&i32::try_from(*v).unwrap_or(i32::MAX).to_le_bytes());
        }
    }
    PlyOut { bytes: out, vertices: verts.len(), faces: faces.len() }
}

/// `ToUint8(x)` as a `Uint8Array` store does it.
fn to_u8(x: f64) -> u8 {
    if !x.is_finite() {
        return 0;
    }
    u8::try_from(x.trunc().rem_euclid(256.0) as i64).unwrap_or(0)
}
