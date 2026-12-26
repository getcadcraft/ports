//! io/fbx-export.js: ModelCraft → FBX binary 7.4 (0.13 ORS5.2): one group node for the model, a node per placement (an
//! instance's own matrix is its node's matrix, so components stay shared), a mesh node for a definition that holds faces
//! of its own, one material per paint, units from the model's display unit, Z up turned to Y up (or kept for `up` = `Z`,
//! 0.16 MW.1104). The file itself is written by [`crate::fbx_write`].
//!
//! Also here: `setMembers` and `leaveOutMember` of game-set-names.js (the levels of detail and collision shapes of a game
//! set are placements named `X_LOD0` / `X_LOD1…` / `UCX_X_01` / `UBX_X_01`), which only this writer in the tree uses.
//!
//! The JavaScript reads a mesh definition's `def.maps` (0.14 MW.596: normal / occlusion pictures); `cc_m3d::def::Def`
//! has no such field, so the caller passes them in `maps` (what [`crate::gltf_import`] and [`crate::fbx_import`] return).

use std::collections::{HashMap, HashSet};

use cc_m3d::Model;
use cc_m3d::def::{Def, face_normal, face_tris};
use cc_m3d::edges::smooth_normals;
use cc_m3d::js;
use cc_m3d::mesh_paint::corner_color;
use cc_m3d::paint::{image_id, image_uv, is_image_paint, is_material_paint};
use cc_m3d::vec::{IDENT, M4, P3, len, norm};
use serde_json::{Map, Value, json};

use crate::fbx_write::{FbxDate, WImage, WMaterial, WMesh, WNode, WOpts, WScene, WTexture, unit_of, write_fbx};
use crate::formats_small::hex3;
use crate::jsx::base64_node;
use crate::util::paint_hex;

/// What `exportFbx` returns: the file, the pictures to save beside it, and the report.
#[derive(Clone, Debug)]
pub struct FbxExport {
    pub bytes: Vec<u8>,
    pub pictures: Vec<(String, Vec<u8>)>,
    pub report: Map<String, Value>,
}

/// `nameOfPlacement(model, inst)`.
fn name_of_placement(model: &Model, inst: &cc_m3d::def::Inst) -> String {
    match inst.name.as_deref().filter(|s| !s.is_empty()) {
        Some(n) => n.to_string(),
        None => model.def(&inst.def).map(|d| d.name.clone()).unwrap_or_default(),
    }
}

/// `/^U(?:CX|BX)_(.+)_\d{2,3}$/` → the base name.
fn collision_base(n: &str) -> Option<&str> {
    let rest = n.strip_prefix("UCX_").or_else(|| n.strip_prefix("UBX_"))?;
    let i = rest.rfind('_')?;
    let digits = &rest[i + 1..];
    if !(2..=3).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let base = &rest[..i];
    if base.is_empty() || base.contains(['\n', '\r', '\u{2028}', '\u{2029}']) { None } else { Some(base) }
}

/// `/^(.+)_LOD[1-9]\d?$/` → the base name.
fn lod_base(n: &str) -> Option<&str> {
    let i = n.rfind("_LOD")?;
    let d = &n[i + 4..];
    let b = d.as_bytes();
    let ok = match b.len() {
        1 => (b'1'..=b'9').contains(&b[0]),
        2 => (b'1'..=b'9').contains(&b[0]) && b[1].is_ascii_digit(),
        _ => false,
    };
    let base = &n[..i];
    if !ok || base.is_empty() || base.contains(['\n', '\r', '\u{2028}', '\u{2029}']) { None } else { Some(base) }
}

/// `setMembers(model, def)`: the placements of `def` that are levels or collision shapes of an object standing beside them.
pub fn set_members(model: &Model, def: &Def) -> HashSet<u64> {
    let mut out = HashSet::new();
    if def.insts.is_empty() {
        return out;
    }
    let names: Vec<(f64, String)> = def.insts.iter().map(|(id, i)| (id, name_of_placement(model, i))).collect();
    let mut bases: HashSet<&str> = HashSet::new();
    for (_, n) in &names {
        if n.encode_utf16().count() > 5 && n.ends_with("_LOD0") {
            bases.insert(&n[..n.len() - 5]);
        }
    }
    if bases.is_empty() {
        return out;
    }
    for (id, n) in &names {
        let m = collision_base(n).or_else(|| lod_base(n));
        if m.is_some_and(|b| bases.contains(b)) {
            out.insert(cc_m3d::omap::kb(*id));
        }
    }
    out
}

/// `hasGameSet(model)`.
pub fn has_game_set(model: &Model) -> bool {
    model.defs.values().any(|d| !set_members(model, d).is_empty())
}

/// `leaveOutMember(inst, write, off)`: `write` true: written, also on a hidden tag; false: left out; none: as the model shows it.
pub fn leave_out_member(inst: &cc_m3d::def::Inst, write: Option<bool>, off: &HashSet<String>) -> bool {
    write == Some(false) || (write.is_none() && inst.tag.as_deref().is_some_and(|t| !t.is_empty() && off.contains(t)))
}

fn r6(x: f64) -> f64 {
    js::round(x * 1e6) / 1e6
}

/// A vertex key: equal when the JavaScript's key text is (−0 is 0, every NaN is one).
fn kbits(x: f64) -> u64 {
    if x.is_nan() {
        f64::NAN.to_bits()
    } else if x == 0.0 {
        0
    } else {
        x.to_bits()
    }
}

struct MeshOut {
    id: String,
    materials: Vec<String>,
}

struct Ex<'a> {
    model: &'a Model,
    maps: &'a HashMap<String, Map<String, Value>>,
    counts: (f64, f64, f64, f64, f64, f64), // objects, placements, triangles, materials, textures, hidden
    materials: Vec<WMaterial>,
    mat_of: HashMap<String, String>,
    pictures: Vec<WImage>,
    picture_ix: HashMap<String, Option<usize>>,
    taken: HashSet<String>,
    meshes: Vec<WMesh>,
    mesh_of: HashMap<String, Option<usize>>,
    mesh_outs: Vec<MeshOut>,
    nodes: Vec<WNode>,
    name: String,
    game_set: Option<bool>,
    off: HashSet<String>,
}

fn strip_ext(s: &str) -> &str {
    let l = s.to_ascii_lowercase();
    for e in [".png", ".jpg", ".jpeg", ".webp"] {
        if l.ends_with(e) {
            return &s[..s.len() - e.len()];
        }
    }
    s
}

fn strip_ext_any(s: &str) -> String {
    // /\.[a-z]+$/i
    let b = s.as_bytes();
    let n = b.iter().rev().take_while(|c| c.is_ascii_alphabetic()).count();
    if n > 0 && s.len() > n && b[s.len() - n - 1] == b'.' { s[..s.len() - n - 1].to_string() } else { s.to_string() }
}

impl Ex<'_> {
    fn picture(&mut self, im_id: &str) -> Option<usize> {
        if let Some(p) = self.picture_ix.get(im_id) {
            return *p;
        }
        let r = self.model.images.get(&im_id.to_string()).filter(|im| !im.data.is_empty()).map(|im| {
            let ext = match im.mime.as_str() {
                "image/jpeg" => ".jpg",
                "image/webp" => ".webp",
                _ => ".png",
            };
            let raw = if im.name.is_empty() { im_id } else { &im.name };
            let mut stem = String::new();
            let mut in_run = false;
            for c in strip_ext(raw).chars() {
                if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 0x20 {
                    if !in_run {
                        stem.push('_');
                    }
                    in_run = true;
                } else {
                    stem.push(c);
                    in_run = false;
                }
            }
            let stem = js::trim(&stem);
            let stem = if stem.is_empty() { im_id } else { stem };
            let mut file = format!("{stem}{ext}");
            let mut n = 2;
            while self.taken.contains(&file.to_lowercase()) {
                file = format!("{stem} {n}{ext}");
                n += 1;
            }
            self.taken.insert(file.to_lowercase());
            WImage { id: im_id.to_string(), name: file, bytes: base64_node(&im.data) }
        });
        let ix = r.map(|p| {
            self.pictures.push(p);
            self.pictures.len() - 1
        });
        self.picture_ix.insert(im_id.to_string(), ix);
        ix
    }

    fn textures_of(&mut self, paint: Option<&str>, maps: Option<&Maps>) -> Vec<WTexture> {
        let Some(maps) = maps else { return Vec::new() };
        let mut out = Vec::new();
        let mut add = |ex: &mut Self, slot: &str, im: &str, uv: &str| {
            if ex.picture(im).is_some() {
                out.push(WTexture { slot: slot.into(), image: im.into(), uv_set: Some(uv.into()) });
            }
        };
        if let Some(p) = paint.filter(|p| is_image_paint(p)) {
            add(self, "DiffuseColor", &image_id(p), "UVMap");
        }
        if let Some(n) = &maps.normal {
            add(self, "NormalMap", n, &maps.uv_set);
        }
        if let Some(o) = &maps.occlusion {
            add(self, "AmbientColor", o, &maps.uv_set);
        }
        out
    }

    fn material(&mut self, paint: Option<&str>, colored: bool, maps: Option<&Maps>) -> String {
        let paint = paint.filter(|p| !p.is_empty());
        let mut k = paint.map_or(if colored { "*" } else { "" }, |p| p).to_string();
        if let Some(m) = maps {
            k.push_str(&format!("|bk:{}|{}|{}", m.normal.as_deref().unwrap_or(""), m.occlusion.as_deref().unwrap_or(""), m.uv_set));
        }
        if let Some(id) = self.mat_of.get(&k) {
            return id.clone();
        }
        let hex = paint.map(paint_hex);
        let nm = match paint {
            None => "Default".to_string(),
            Some(p) if is_image_paint(p) => {
                let id = image_id(p);
                let nm = self.model.images.get(&id).map(|i| i.name.clone()).filter(|s| !s.is_empty()).unwrap_or(id);
                format!("Texture {}", strip_ext_any(&nm))
            }
            Some(p) if is_material_paint(p) => format!("Material {}", p.get(4..).unwrap_or("")),
            Some(p) => format!("Colour {}", p.get(1..).unwrap_or("").to_lowercase()),
        };
        if paint.is_some_and(is_image_paint) {
            self.counts.4 += 1.0;
        }
        let id = format!("m{}", self.materials.len());
        let textures = self.textures_of(paint, maps);
        let color = match &hex {
            Some(h) => hex3(h).to_vec(),
            None if colored => vec![1.0, 1.0, 1.0],
            None => vec![0.8, 0.8, 0.8],
        };
        self.materials.push(WMaterial { id: id.clone(), name: nm, color: Some(color), opacity: None, textures });
        self.mat_of.insert(k, id.clone());
        self.counts.3 += 1.0;
        id
    }

    /// One definition's triangles, vertices split by (point, normal, uv).
    #[allow(clippy::too_many_lines)]
    fn build(&mut self, d: &Def, pc: Option<&str>) -> Option<usize> {
        let mut positions: Vec<f64> = Vec::new();
        let mut normals: Vec<f64> = Vec::new();
        let mut uvs: Vec<f64> = Vec::new();
        let mut uvs2: Vec<f64> = Vec::new();
        let mut colors: Vec<f64> = Vec::new();
        let mut indices: Vec<i32> = Vec::new();
        let mut tri_paint: Vec<String> = Vec::new();
        let uv1 = d.mesh.as_ref().and_then(|m| m.attr_array("uv.1"));
        let col = d.mesh.as_ref().and_then(|m| m.attr_array("color"));
        let mut keys: HashMap<Vec<u64>, i32> = HashMap::new();
        let mut any_uv = false;
        let mut vert = |p: P3, n: P3, uv: Option<[f64; 2]>, c: Option<[f64; 4]>, uv2: Option<[f64; 2]>| -> i32 {
            let mut k: Vec<u64> = Vec::with_capacity(16);
            k.extend(p.iter().chain(n.iter()).map(|x| kbits(r6(*x))));
            k.push(u64::from(uv.is_some()) | (u64::from(c.is_some()) << 1) | (u64::from(uv2.is_some()) << 2) | 0x100);
            if let Some(u) = uv {
                k.extend(u.iter().map(|x| kbits(r6(*x))));
            }
            if let Some(c) = c {
                k.extend(c.iter().map(|x| kbits(*x)));
            }
            if let Some(u) = uv2 {
                k.extend(u.iter().map(|x| kbits(r6(*x))));
            }
            if let Some(i) = keys.get(&k) {
                return *i;
            }
            let i = (positions.len() / 3) as i32;
            keys.insert(k, i);
            positions.extend_from_slice(&p);
            normals.extend_from_slice(&n);
            uvs.push(uv.map_or(0.0, |u| u[0]));
            uvs.push(uv.map_or(0.0, |u| u[1]));
            if uv.is_some() {
                any_uv = true;
            }
            if let Some(c) = c {
                colors.extend_from_slice(&c);
            }
            if let Some(u) = uv2 {
                uvs2.extend_from_slice(&u);
            }
            i
        };
        if let Some(m) = &d.mesh {
            let nc = m.corner_normals(false);
            let uv = m.attr_array("uv");
            let t = m.triangulate(false);
            for ti in 0..t.n {
                let paint: Option<String> =
                    m.face_paint(t.face[ti]).filter(|s| !s.is_empty()).or_else(|| pc.filter(|s| !s.is_empty()).map(str::to_string));
                let img = paint.as_deref().is_some_and(is_image_paint);
                let mut tri = [0i32; 3];
                for c in 0..3 {
                    let h = t.tri[ti * 3 + c];
                    let v = m.half_edge_vertex(h);
                    let p = m.pos(v);
                    let hu = h as usize;
                    let uv2 = uv1.map(|u| [u.get(hu * 2).copied().unwrap_or(f64::NAN), u.get(hu * 2 + 1).copied().unwrap_or(f64::NAN)]);
                    let uvv = if let Some(u) = uv {
                        Some([u.get(hu * 2).copied().unwrap_or(f64::NAN), u.get(hu * 2 + 1).copied().unwrap_or(f64::NAN)])
                    } else if img {
                        Some(image_uv(paint.as_deref().unwrap_or(""), p).unwrap_or([f64::NAN, f64::NAN]))
                    } else {
                        uv2
                    };
                    let cc = col.map(|a| {
                        let mut o = [0.0; 4];
                        corner_color(a, hu, &mut o);
                        o
                    });
                    let n = norm([
                        f64::from(nc.get(hu * 3).copied().unwrap_or(f32::NAN)),
                        f64::from(nc.get(hu * 3 + 1).copied().unwrap_or(f32::NAN)),
                        f64::from(nc.get(hu * 3 + 2).copied().unwrap_or(f32::NAN)),
                    ]);
                    tri[c] = vert(p, n, uvv, cc, uv2);
                }
                if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
                    continue;
                }
                indices.extend_from_slice(&tri);
                tri_paint.push(paint.unwrap_or_default());
            }
        } else {
            let smooth = smooth_normals(d);
            for (fid, f) in d.faces.iter() {
                if f.hidden {
                    continue;
                }
                let n0 = face_normal(d, f);
                if !js::truthy(len(n0)) {
                    continue;
                }
                let paint: Option<&str> = f.color.as_deref().filter(|s| !s.is_empty()).or(pc.filter(|s| !s.is_empty()));
                let img = paint.is_some_and(is_image_paint);
                let pieces: Vec<[f64; 3]> = if f.loops.len() == 1 && f.loops[0].len() == 3 {
                    vec![[f.loops[0][0], f.loops[0][1], f.loops[0][2]]]
                } else {
                    face_tris(d, f)
                };
                for lp in pieces {
                    let mut tri = [0i32; 3];
                    for (c, v) in lp.iter().enumerate() {
                        let p = d.v(*v);
                        let mut key = js::num_str(fid);
                        key.push('|');
                        js::push_num(&mut key, *v);
                        let n = norm(smooth.get(&key).copied().unwrap_or(n0));
                        let uvv = if img { Some(image_uv(paint.unwrap_or(""), p).unwrap_or([f64::NAN, f64::NAN])) } else { None };
                        tri[c] = vert(p, n, uvv, None, None);
                    }
                    indices.extend_from_slice(&tri);
                    tri_paint.push(paint.unwrap_or("").to_string());
                }
            }
        }
        if indices.is_empty() {
            return None;
        }
        let maps = if d.mesh.is_some() {
            self.maps.get(&d.id).map(|m| {
                let s = |k: &str| m.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
                let has_uv = d.mesh.as_ref().is_some_and(|me| me.attr_array("uv").is_some());
                Maps {
                    normal: s("normal"),
                    occlusion: s("occlusion"),
                    uv_set: if m.get("set").and_then(Value::as_str) == Some("uv.1") && has_uv { "LightMapUV" } else { "UVMap" }.to_string(),
                }
            })
        } else {
            None
        };
        let mut order: Vec<String> = Vec::new();
        let mut slot: HashMap<String, i32> = HashMap::new();
        let colored = col.is_some();
        for p in &tri_paint {
            if !slot.contains_key(p) {
                slot.insert(p.clone(), order.len() as i32);
                let id = self.material(if p.is_empty() { None } else { Some(p) }, colored, maps.as_ref());
                order.push(id);
            }
        }
        let id = format!("g{}", self.meshes.len());
        let tri_material = if order.len() > 1 { Some(tri_paint.iter().map(|p| slot.get(p).copied().unwrap_or(0)).collect()) } else { None };
        self.counts.2 += (indices.len() / 3) as f64;
        self.meshes.push(WMesh {
            id: id.clone(),
            name: if d.name.is_empty() { self.name.clone() } else { d.name.clone() },
            positions,
            indices,
            normals: Some(normals),
            uvs: if any_uv { Some(uvs) } else { None },
            uvs2: if uv1.is_some() { Some(uvs2) } else { None },
            colors: if col.is_some() { Some(colors) } else { None },
            tri_material,
        });
        self.mesh_outs.push(MeshOut { id, materials: order });
        Some(self.mesh_outs.len() - 1)
    }

    fn visit(&mut self, d: &Def, parent: i64, matrix: M4, label: &str, pc: Option<&str>, depth: usize) {
        let key = format!("{}|{}", d.id, pc.unwrap_or(""));
        if !self.mesh_of.contains_key(&key) {
            let m = self.build(d, pc);
            self.mesh_of.insert(key.clone(), m);
        }
        let m = self.mesh_of.get(&key).copied().flatten();
        let mut node = WNode { name: label.to_string(), parent, matrix: Some(matrix.to_vec()), mesh: None, materials: Vec::new() };
        if let Some(mi) = m {
            node.mesh = Some(self.mesh_outs[mi].id.clone());
            node.materials = self.mesh_outs[mi].materials.clone();
            self.counts.0 += 1.0;
        }
        self.nodes.push(node);
        let me = (self.nodes.len() - 1) as i64;
        if depth > 32 {
            return;
        }
        let members = set_members(self.model, d);
        for (iid, inst) in d.insts.iter() {
            let left_out = inst.hidden
                || (if members.contains(&cc_m3d::omap::kb(iid)) {
                    leave_out_member(inst, self.game_set, &self.off)
                } else {
                    inst.tag.as_deref().is_some_and(|t| !t.is_empty() && self.off.contains(t))
                });
            if left_out {
                self.counts.5 += 1.0;
                continue;
            }
            let Some(child) = self.model.def(&inst.def) else { continue };
            self.counts.1 += 1.0;
            let lbl =
                inst.name.as_deref().filter(|s| !s.is_empty()).or(Some(child.name.as_str()).filter(|s| !s.is_empty())).unwrap_or("Group");
            let pcc = inst.color.as_deref().filter(|s| !s.is_empty()).or(pc);
            self.visit(child, me, inst.m, lbl, pcc, depth + 1);
        }
    }
}

struct Maps {
    normal: Option<String>,
    occlusion: Option<String>,
    uv_set: String,
}

/// `exportFbx(model, { name, date, gameSet, up })`. `maps` are the mesh definitions' baked pictures (`def.maps`).
/// `game_set`: `Some(true)` writes levels of detail and collision shapes also on hidden tags, `Some(false)` leaves them out.
pub fn export_fbx(
    model: &Model,
    name: &str,
    date: Option<FbxDate>,
    game_set: Option<bool>,
    up: Option<&str>,
    maps: &HashMap<String, Map<String, Value>>,
) -> Result<FbxExport, String> {
    let mut ex = Ex {
        model,
        maps,
        counts: (0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        materials: Vec::new(),
        mat_of: HashMap::new(),
        pictures: Vec::new(),
        picture_ix: HashMap::new(),
        taken: HashSet::new(),
        meshes: Vec::new(),
        mesh_of: HashMap::new(),
        mesh_outs: Vec::new(),
        nodes: Vec::new(),
        name: name.to_string(),
        game_set,
        off: model.hidden_tags(),
    };
    let root = model.root().ok_or_else(|| "no root".to_string())?;
    ex.visit(root, -1, IDENT, name, None, 0);
    let up_z = up == Some("Z");
    let scene = WScene {
        name: name.to_string(),
        up: "Z".into(),
        unit: Some(unit_of(&model.units)),
        materials: ex.materials.clone(),
        images: ex.pictures.clone(),
        meshes: ex.meshes.clone(),
        nodes: ex.nodes.clone(),
    };
    let opts = WOpts { out_up: if up_z { "Z" } else { "Y" }.into(), date, creator: Some("ModelCraft".into()) };
    let (bytes, rep) = write_fbx(&scene, &opts).map_err(|e| e.to_string())?;
    let c = ex.counts;
    let mut report = Map::new();
    for (k, v) in [("objects", c.0), ("placements", c.1), ("triangles", c.2), ("materials", c.3), ("textures", c.4), ("hidden", c.5)] {
        report.insert(k.into(), json!(v));
    }
    report.insert("up".into(), json!(if up_z { "Z" } else { "Y" }));
    report.insert("nodes".into(), json!(rep.nodes));
    report.insert("units".into(), json!(rep.units));
    report.insert("unitScaleFactor".into(), json!(rep.unit_scale_factor));
    report.insert("sheared".into(), json!(rep.sheared));
    report.insert("baked".into(), json!(rep.baked));
    report.insert("mirrored".into(), json!(rep.mirrored));
    Ok(FbxExport { bytes, pictures: ex.pictures.iter().map(|p| (p.name.clone(), p.bytes.clone())).collect(), report })
}
