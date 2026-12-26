//! io/obj.js `exportObj` / `exportObjFile` (the 0.16 writer: brushed colours, textures, the Up axis choice) and its `brushedOf`,
//! over mesh/paint-export.js `brushedTriangles` (a mesh's brushed `color` layer as one colour per triangle, 0.15 MW.746).
//!
//! The 0.5 writer [`crate::obj::export_obj`] stays. The OBJ text is returned as one string (the JavaScript hands a Blob past 300
//! million characters; a Rust string has no such split). A mesh is told apart by its definition's id (the JavaScript's `uid`).

use std::collections::HashMap;

use cc_m3d::Model;
use cc_m3d::def::{face_normal, face_tris};
use cc_m3d::edges::smooth_normals;
use cc_m3d::js;
use cc_m3d::mesh_paint::{color_to_hex, corner_color, srgb_to_linear, stand_in};
use cc_m3d::mesh_ws::{FL_DEAD, Mesh, Triangulated};
use cc_m3d::paint::{image_id, image_uv, is_image_paint, is_material_paint};
use cc_m3d::vec::{IDENT, P3, apply, apply_dir, det3, len, norm};

use crate::Res;
use crate::jsx::base64_node;
use crate::limit_colors::limit_colors;
use crate::obj::{f6, parse_hex, ws_to_underscore};
use crate::obj_mtl::any_painted;
use crate::util::paint_hex;

/// Colours a brushed model is brought down to (print3d.js `limitColors`).
pub const BRUSH_MAX: usize = 16;
const WHITE_AT: f64 = 0.999;

/// What `brushedTriangles` returns: the triangulation and a colour (or none) per triangle.
pub struct Brushed {
    pub t: Triangulated,
    pub hex: Vec<Option<String>>,
}

/// `/^#[0-9a-f]{6}$/i`.
fn is_hex6(h: &str) -> bool {
    h.len() == 7 && h.starts_with('#') && h.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

/// `brushedTriangles(mesh, baseHex)`: a triangle's colour is the mean of its three corners (in linear light), over the face's own
/// paint as the view draws it. None for a triangle nobody brushed (all corners white), and for a face whose paint only stands in
/// for imported corner colours (those keep the face's paint). None when nothing was brushed.
pub fn brushed_triangles(mesh: &Mesh, base_hex: &dyn Fn(i32) -> Option<String>) -> Option<Brushed> {
    let a = mesh.attr_array("color")?;
    let t = mesh.triangulate(false);
    let mut hex: Vec<Option<String>> = vec![None; t.n];
    let mut c = [0.0f64; 4];
    let mut bases: HashMap<i32, [f64; 3]> = HashMap::new();
    let mut stands: HashMap<i32, bool> = HashMap::new();
    let mut any = false;
    for i in 0..t.n {
        let f = t.face.get(i).copied().unwrap_or(0);
        let (mut r, mut g, mut b, mut painted) = (0.0, 0.0, 0.0, false);
        for k in 0..3 {
            let h = usize::try_from(t.tri.get(i * 3 + k).copied().unwrap_or(0)).unwrap_or(0);
            corner_color(a, h, &mut c);
            r += c[0];
            g += c[1];
            b += c[2];
            if c[0] < WHITE_AT || c[1] < WHITE_AT || c[2] < WHITE_AT {
                painted = true;
            }
        }
        if !painted {
            continue;
        }
        let stand = *stands.entry(f).or_insert_with(|| stand_in(mesh, f));
        if stand {
            continue;
        }
        let m = *bases.entry(f).or_insert_with(|| match base_hex(f) {
            Some(h) if is_hex6(&h) => [1usize, 3, 5]
                .map(|o| srgb_to_linear(f64::from(u8::from_str_radix(h.get(o..o + 2).unwrap_or("00"), 16).unwrap_or(0)) / 255.0)),
            _ => [1.0, 1.0, 1.0],
        });
        if let Some(slot) = hex.get_mut(i) {
            *slot = Some(color_to_hex([(r / 3.0) * m[0], (g / 3.0) * m[1], (b / 3.0) * m[2], 1.0]));
        }
        any = true;
    }
    any.then_some(Brushed { t, hex })
}

/// `brushedOf(model)`: the brushed triangles of every mesh the file holds, keyed definition + placement colour, brought to at most
/// 16 colours. In the order the JavaScript's Map keeps.
pub fn brushed_of(model: &Model) -> Vec<(String, Brushed)> {
    let mut out: Vec<(String, Brushed)> = Vec::new();
    model.walk("root", &IDENT, &mut |d, _wm, _path, pc| {
        let Some(m) = &d.mesh else { return true };
        let key = format!("{}:{}", d.id, pc.unwrap_or(""));
        if out.iter().any(|(k, _)| *k == key) {
            return true;
        }
        let pc = pc.filter(|s| !s.is_empty());
        let base = |f: i32| -> Option<String> {
            let c = m.face_paint(f).filter(|s| !s.is_empty()).or_else(|| pc.map(str::to_string))?;
            Some(paint_hex(&c))
        };
        if let Some(b) = brushed_triangles(m, &base) {
            out.push((key, b));
        }
        true
    });
    let all: Vec<Option<&str>> = out.iter().flat_map(|(_, b)| b.hex.iter().map(Option::as_deref)).collect();
    let map: HashMap<String, String> = limit_colors(&all, BRUSH_MAX).into_iter().collect();
    for (_, b) in &mut out {
        for c in b.hex.iter_mut().flatten() {
            if let Some(n) = map.get(c.as_str()).filter(|n| !n.is_empty()) {
                *c = n.clone();
            }
        }
    }
    out
}

/// The numbers `exportObj` reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjReport {
    pub objects: usize,
    pub faces: usize,
    pub textures: usize,
    pub brushed: usize,
}

/// `{ obj, mtl, mtlName, images, report }`.
#[derive(Clone, Debug)]
pub struct ObjOut {
    pub obj: String,
    pub mtl: Option<String>,
    pub mtl_name: Option<String>,
    /// (file name inside the zip, bytes)
    pub images: Vec<(String, Vec<u8>)>,
    pub report: ObjReport,
}

fn safe(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
            gap = false;
        } else if !gap {
            out.push('_');
            gap = true;
        }
    }
    let out = js::slice16(&out, 60);
    if out.is_empty() { "texture".into() } else { out }
}

/// `.replace(/\.[a-z]+$/i, '')`.
fn strip_ext(s: &str) -> String {
    if let Some(i) = s.rfind('.') {
        let tail = s.get(i + 1..).unwrap_or("");
        if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_alphabetic()) {
            return s.get(..i).unwrap_or(s).to_string();
        }
    }
    s.to_string()
}

fn ext_of(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    }
}

fn nums6(v: &[f64]) -> String {
    let mut s = String::new();
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        f6(*x, &mut s);
    }
    s
}

#[derive(Default)]
struct Pool {
    keys: HashMap<String, usize>,
    list: Vec<String>,
    base: usize,
}
impl Pool {
    fn at(&mut self, k: String) -> usize {
        if let Some(i) = self.keys.get(&k) {
            return *i;
        }
        let i = self.base + self.list.len();
        self.keys.insert(k.clone(), i);
        self.list.push(k);
        i
    }
}

/// `exportObj(model, { base, up })`: `up` 'z' keeps the file Z up (points and normals as the model has them); anything else turns
/// Z up into Y up.
pub fn export_obj_up(model: &Model, base: &str, up: &str) -> Res<ObjOut> {
    export_obj_file(model, base, up == "z")
}

/// `exportObjFile(model, base)` with `zUpFile` as `z_up`.
pub fn export_obj_file(model: &Model, base: &str, z_up: bool) -> Res<ObjOut> {
    let brushed = brushed_of(model);
    let painted = any_painted(model, !brushed.is_empty());
    let mut lines: Vec<String> = Vec::new();
    lines.push(if z_up {
        "# ModelCraft OBJ export — meters, Z up".into()
    } else {
        "# ModelCraft OBJ export — meters, Y up (converted from the model's Z up)".to_string()
    });
    if painted {
        lines.push(format!("mtllib {}.mtl", safe(base)));
    }
    let mut report = ObjReport {
        brushed: brushed.iter().flat_map(|(_, b)| b.hex.iter().flatten()).collect::<std::collections::HashSet<_>>().len(),
        ..ObjReport::default()
    };
    let zy = |p: P3| if z_up { p } else { [p[0], p[2], -p[1]] };
    let mut mat_names: Vec<(String, String)> = Vec::new();
    let mut images: Vec<(String, Vec<u8>)> = Vec::new();
    let mut image_file: HashMap<String, String> = HashMap::new();
    let mut mat_name = |paint: Option<&str>, report: &mut ObjReport| -> String {
        let k = paint.unwrap_or("");
        if let Some((_, n)) = mat_names.iter().find(|(p, _)| p == k) {
            return n.clone();
        }
        let paint = paint.filter(|p| !p.is_empty());
        let mut nm = match paint {
            None => "Default".to_string(),
            Some(p) if is_image_paint(p) => {
                let id = image_id(p);
                let name = model.images.get(id.as_str()).map(|im| im.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
                format!("Texture_{}", strip_ext(&safe(&name)))
            }
            Some(p) if is_material_paint(p) => format!("Material_{}", p.get(4..).unwrap_or("")),
            Some(p) => format!("Colour_{}", p.get(1..).unwrap_or("").to_lowercase()),
        };
        while mat_names.iter().any(|(_, n)| *n == nm) {
            nm.push('_');
        }
        mat_names.push((k.to_string(), nm.clone()));
        if let Some(p) = paint.filter(|p| is_image_paint(p)) {
            let id = image_id(p);
            if !image_file.contains_key(&id)
                && let Some(im) = model.images.get(id.as_str())
            {
                let name = if im.name.is_empty() { id.clone() } else { im.name.clone() };
                let file = format!("textures/{}.{}", strip_ext(&safe(&name)), ext_of(&im.mime));
                image_file.insert(id.clone(), file.clone());
                images.push((file, base64_node(&im.data)));
                report.textures += 1;
            }
        }
        nm
    };
    let (mut v_base, mut t_base, mut n_base) = (1usize, 1usize, 1usize);
    let mut cur_mat: Option<String> = None;
    let mut failed: Option<cc_m3d::Error> = None;
    model.walk("root", &IDENT, &mut |d, wm, path, pc| {
        if failed.is_some() {
            return true;
        }
        let pc = pc.filter(|s| !s.is_empty());
        let mirror = det3(wm) < 0.0;
        let raw = if path.is_empty() {
            if d.name.is_empty() { "Model".to_string() } else { d.name.clone() }
        } else {
            format!("{} {}", d.name, path.iter().map(|x| js::num_str(*x)).collect::<Vec<_>>().join("."))
        };
        let name = ws_to_underscore(&raw);
        let mut vs: Vec<P3> = Vec::new();
        let mut ts = Pool { base: t_base, ..Pool::default() };
        let mut ns = Pool { base: n_base, ..Pool::default() };
        let mut fl: Vec<(String, String)> = Vec::new();
        if let Some(m) = &d.mesh {
            let nc = m.corner_normals(false);
            let uv = m.attr_array("uv");
            let mut vmap: HashMap<i32, usize> = HashMap::new();
            let key = format!("{}:{}", d.id, pc.unwrap_or(""));
            let b = brushed.iter().find(|(k, _)| *k == key).map(|(_, b)| b);
            let mut tris: HashMap<i32, Vec<usize>> = HashMap::new();
            if let Some(b) = b {
                for i in 0..b.t.n {
                    tris.entry(b.t.face.get(i).copied().unwrap_or(0)).or_default().push(i);
                }
            }
            for f in 0..i32::try_from(m.nf).unwrap_or(0) {
                if m.face_flag(f, FL_DEAD) {
                    continue;
                }
                let corners = m.face_corners(f);
                if corners.len() < 3 {
                    continue;
                }
                let mut paint: Option<String> = m.face_paint(f).filter(|s| !s.is_empty()).or_else(|| pc.map(str::to_string));
                let own: &[usize] = tris.get(&f).map_or(&[], Vec::as_slice);
                let colors: Vec<Option<String>> = own.iter().map(|i| b.and_then(|b| b.hex.get(*i).cloned().flatten())).collect();
                let split = colors.iter().any(|c| *c != colors[0]);
                if !split && let Some(c) = colors.first().cloned().flatten() {
                    paint = Some(c);
                }
                let mut write = |ring: &[i32], mat: Option<&str>, report: &mut ObjReport, failed: &mut Option<cc_m3d::Error>| {
                    let img = mat.is_some_and(is_image_paint);
                    let seq: Vec<i32> = if mirror { ring.iter().rev().copied().collect() } else { ring.to_vec() };
                    let mut refs: Vec<String> = Vec::new();
                    for h in seq {
                        let v = m.half_edge_vertex(h);
                        let p = m.pos(v);
                        let hu = usize::try_from(h).unwrap_or(0);
                        let uvv: Option<[f64; 2]> = match uv {
                            Some(u) => Some([u.get(hu * 2).copied().unwrap_or(f64::NAN), u.get(hu * 2 + 1).copied().unwrap_or(f64::NAN)]),
                            None if img => match mat.map(|mm| image_uv(mm, p)).transpose() {
                                Ok(x) => x,
                                Err(e) => {
                                    *failed = Some(e);
                                    return;
                                }
                            },
                            None => None,
                        };
                        let nn = |k: usize| nc.get(hu * 3 + k).map_or(f64::NAN, |x| f64::from(*x));
                        let n = norm(apply_dir(wm, [nn(0), nn(1), nn(2)]));
                        let vi = *vmap.entry(v).or_insert_with(|| {
                            vs.push(zy(apply(wm, p)));
                            v_base + vs.len() - 1
                        });
                        let tpart =
                            uvv.map(|u| ts.at(format!("{} {}", nums6(&[u[0]]), nums6(&[u[1]])))).map_or(String::new(), |i| i.to_string());
                        let zn = zy(n);
                        let ni = ns.at(nums6(&zn));
                        refs.push(format!("{vi}/{tpart}/{ni}"));
                    }
                    fl.push((mat_name(mat, report), format!("f {}", refs.join(" "))));
                };
                if !split {
                    write(&corners, paint.as_deref(), &mut report, &mut failed);
                } else if let Some(b) = b {
                    for &i in own {
                        let ring: Vec<i32> = (0..3).map(|k| b.t.tri.get(i * 3 + k).copied().unwrap_or(0)).collect();
                        let col = b.hex.get(i).cloned().flatten();
                        write(&ring, col.as_deref().or(paint.as_deref()), &mut report, &mut failed);
                    }
                }
                if failed.is_some() {
                    return true;
                }
            }
        } else {
            let mut vmap: HashMap<u64, usize> = HashMap::new();
            let smooth = smooth_normals(d);
            for (fid, f) in d.faces.iter() {
                let n0 = face_normal(d, f);
                if !js::truthy(len(n0)) {
                    continue;
                }
                let paint: Option<&str> = f.color.as_deref().filter(|s| !s.is_empty()).or(pc);
                let img = paint.is_some_and(is_image_paint);
                let pieces: Vec<Vec<f64>> =
                    if f.loops.len() == 1 { f.loops.clone() } else { face_tris(d, f).iter().map(|t| t.to_vec()).collect() };
                for mut lp in pieces {
                    if mirror {
                        lp.reverse();
                    }
                    let mut refs: Vec<String> = Vec::new();
                    for v in &lp {
                        let p = d.v(*v);
                        let mut k = js::num_str(fid);
                        k.push('|');
                        js::push_num(&mut k, *v);
                        let n = norm(apply_dir(wm, smooth.get(&k).copied().unwrap_or(n0)));
                        let vi = *vmap.entry(v.to_bits()).or_insert_with(|| {
                            vs.push(zy(apply(wm, p)));
                            v_base + vs.len() - 1
                        });
                        let tpart = if img {
                            match paint.map(|pp| image_uv(pp, p)).transpose() {
                                Ok(Some(u)) => ts.at(format!("{} {}", nums6(&[u[0]]), nums6(&[u[1]]))).to_string(),
                                Ok(None) => String::new(),
                                Err(e) => {
                                    failed = Some(e);
                                    return true;
                                }
                            }
                        } else {
                            String::new()
                        };
                        let ni = ns.at(nums6(&zy(n)));
                        refs.push(format!("{vi}/{tpart}/{ni}"));
                    }
                    fl.push((mat_name(paint, &mut report), format!("f {}", refs.join(" "))));
                }
            }
        }
        if fl.is_empty() {
            return true;
        }
        lines.push(format!("o {name}"));
        for p in &vs {
            lines.push(format!("v {}", nums6(p)));
        }
        for k in &ts.list {
            lines.push(format!("vt {k}"));
        }
        for k in &ns.list {
            lines.push(format!("vn {k}"));
        }
        let nf = fl.len();
        for (mat, text) in fl {
            if cur_mat.as_deref() != Some(mat.as_str()) {
                if painted {
                    lines.push(format!("usemtl {mat}"));
                }
                cur_mat = Some(mat);
            }
            lines.push(text);
        }
        v_base += vs.len();
        t_base += ts.list.len();
        n_base += ns.list.len();
        report.objects += 1;
        report.faces += nf;
        true
    });
    if let Some(e) = failed {
        return Err(e);
    }
    let mut mtl: Vec<String> = vec!["# ModelCraft materials".into()];
    for (paint, nm) in &mat_names {
        let rgb: [String; 3] = if paint.is_empty() {
            ["0.800000".into(), "0.800000".into(), "0.800000".into()]
        } else {
            let h = paint_hex(paint);
            [1usize, 3, 5].map(|o| js::to_fixed(parse_hex(h.get(o..o + 2).unwrap_or("")) / 255.0, 6))
        };
        mtl.extend([
            "".into(),
            format!("newmtl {nm}"),
            format!("Kd {}", rgb.join(" ")),
            "Ka 0 0 0".into(),
            "Ks 0 0 0".into(),
            "d 1".into(),
            "illum 1".into(),
        ]);
        if !paint.is_empty() && is_image_paint(paint) {
            if let Some(f) = image_file.get(&image_id(paint)) {
                mtl.push(format!("map_Kd {f}"));
            }
        }
    }
    let obj = format!("{}\n", lines.join("\n"));
    if !painted {
        return Ok(ObjOut { obj, mtl: None, mtl_name: None, images, report });
    }
    Ok(ObjOut { obj, mtl: Some(format!("{}\n", mtl.join("\n"))), mtl_name: Some(format!("{}.mtl", safe(base))), images, report })
}
