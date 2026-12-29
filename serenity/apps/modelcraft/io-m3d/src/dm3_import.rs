//! io/3dm-import.js: a Rhino `.3dm` model into ModelCraft (0.7 SU.810): meshes as they are, curves as edges, blocks as
//! components placed where the file places them, layers as tags, colours as paints, in metres. What is not read is said.
//!
//! This is the importer on its own: it takes the scene cc-3dm's reader returns (`open3dm`: units, layers, items, blocks,
//! report, notes) as a [`Scene3dm`]. The reader itself (`io/3dm/*.js`: archive, objects, tess, cdt, earcut, geom, scene,
//! read, write, zlib; about 2,700 lines) is `dm3_archive`, `dm3_objects`, `dm3_geom`, `dm3_cdt`, `dm3_tess`, `dm3_read` and
//! `dm3_write`; [`read_3dm_file`] runs it. The words of the
//! reader's notes (`msg`, `3dm/messages.js`) are here.
//!
//! One gap in the kernel: `Inst` has no `userText` field yet (the JavaScript keeps a placement's user text in the file), so
//! the placements are counted in the report as the JavaScript counts them, but their text is not kept.

use serde_json::{Map, Value};

use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh};
use cc_m3d::vec::IDENT;

use crate::i18n::{lookup, t};
use crate::meshimp::mark_sharp;
use crate::util::skip as skip_into;

const MAX_DEPTH: usize = 16;

/// `cc-3dm`'s sentences (`3dm/messages.js` MESSAGES), keys `ccdm.*`.
const MESSAGES: &[(&str, &str)] = &[
    ("ccdm.not_3dm", "This is not a 3D model file in the .3dm format."),
    ("ccdm.damaged", "This .3dm file is damaged: {reason}."),
    ("ccdm.too_big", "This .3dm file is larger than CadCraft reads ({what})."),
    ("ccdm.unsupported", "This .3dm file uses something CadCraft does not read yet: {what}."),
    ("ccdm.damaged.header", "its first line does not name a version"),
    ("ccdm.damaged.short", "it ends in the middle of a record"),
    ("ccdm.damaged.count", "a count is larger than the file"),
    ("ccdm.damaged.chunk", "a record ({tc}) is longer than the part of the file around it"),
    ("ccdm.damaged.layout", "a record ({tc}) is not where it should be"),
    ("ccdm.damaged.index", "a {what} number points past its list"),
    ("ccdm.damaged.zip", "a compressed block does not unpack"),
    ("ccdm.damaged.object", "object {n} cannot be read"),
    ("ccdm.unsupported.version", "file version {version}"),
    ("ccdm.too_big.count", "{n} items in one list"),
    ("ccdm.too_big.objects", "{n} objects"),
    ("ccdm.too_big.triangles", "more than {n} triangles"),
    ("ccdm.note.no_objects", "The file has no objects."),
    ("ccdm.note.skipped", "{n} objects of a kind CadCraft does not read yet were left out ({kinds})."),
    ("ccdm.note.unreadable", "{n} objects could not be read and were left out."),
    ("ccdm.note.subd", "{n} SubD objects were left out: turn them into meshes or polysurfaces in the program that made the file first."),
    ("ccdm.note.points", "{n} points and point clouds were left out."),
    ("ccdm.note.surfaces", "{n} faces lie on a kind of surface CadCraft does not read yet and were left out ({kinds})."),
    ("ccdm.note.mitered", "{n} extrusions have mitered ends; they came in with square ends."),
    ("ccdm.note.render_mesh", "{n} faces came in from the render mesh saved in the file."),
    ("ccdm.note.missing_block", "{n} block placements name a block that is not in the file."),
    ("ccdm.note.linked_block", "{n} blocks are linked from other files, which were not read."),
    ("ccdm.note.capped", "{n} faces reached the triangle limit and came in coarser."),
    ("ccdm.kind.text_dot", "text dots"),
    ("ccdm.kind.text", "texts"),
    ("ccdm.kind.leader", "leaders"),
    ("ccdm.kind.dimension", "dimensions"),
    ("ccdm.kind.hatch", "hatches"),
    ("ccdm.kind.light", "lights"),
    ("ccdm.kind.detail", "layout details"),
    ("ccdm.kind.curve_proxy", "curve copies"),
    ("ccdm.kind.curve_on_surface", "curves on surfaces"),
    ("ccdm.kind.surface_proxy", "surface copies"),
    ("ccdm.kind.offset_surface", "offset surfaces"),
    ("ccdm.kind.clipping_plane", "clipping planes"),
    ("ccdm.kind.point_grid", "point grids"),
    ("ccdm.kind.morph_control", "cage edits"),
    ("ccdm.kind.old_brep", "polysurfaces in an old layout"),
    ("ccdm.kind.instance_definition", "block definitions"),
    ("ccdm.kind.layer", "layers"),
    ("ccdm.kind.material", "materials"),
    ("ccdm.kind.other", "other objects"),
    ("ccdm.surface.nurbs_surface", "NURBS surfaces"),
    ("ccdm.surface.plane_surface", "planes"),
    ("ccdm.surface.rev_surface", "surfaces of revolution"),
    ("ccdm.surface.sum_surface", "extruded curves"),
    ("ccdm.surface.surface_proxy", "surface copies"),
    ("ccdm.surface.offset_surface", "offset surfaces"),
    ("ccdm.surface.clipping_plane", "clipping planes"),
    ("ccdm.surface.extrusion", "extrusions"),
    ("ccdm.surface.other", "other surfaces"),
    ("ccdm.surface.trims", "{kind} with trims CadCraft could not follow"),
];

/// `msg(key, fills)` of `3dm/messages.js`: the page's catalog when it has the key, else the English above; a fill that is
/// not given stays as `{name}`; `{{` and `}}` are braces; an unknown key is its own text.
pub fn msg(key: &str, fills: &[(String, String)]) -> String {
    let pairs: Vec<(&str, &str)> = fills.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if lookup(key).is_some() {
        return t(key, &pairs);
    }
    let Some((_, s)) = MESSAGES.iter().find(|(k, _)| *k == key) else { return key.to_string() };
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '{' && cs.get(i + 1) == Some(&'{') {
            out.push('{');
            i += 2;
        } else if c == '}' && cs.get(i + 1) == Some(&'}') {
            out.push('}');
            i += 2;
        } else if c == '{' {
            let mut j = i + 1;
            let first_ok = cs.get(j).is_some_and(|x| x.is_ascii_alphabetic() || *x == '_');
            if first_ok {
                while cs.get(j).is_some_and(|x| x.is_ascii_alphanumeric() || *x == '_') {
                    j += 1;
                }
            }
            if first_ok && cs.get(j) == Some(&'}') {
                let name: String = cs[i + 1..j].iter().collect();
                match fills.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(v),
                    None => {
                        out.push('{');
                        out.push_str(&name);
                        out.push('}');
                    }
                }
                i = j + 1;
            } else {
                out.push('{');
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// A layer: its name and whether it shows.
#[derive(Clone, Debug)]
pub struct Layer3dm {
    pub name: String,
    pub visible: bool,
}

/// One user-text entry.
#[derive(Clone, Debug, Default)]
pub struct UserText {
    pub key: String,
    pub value: String,
    pub on: Option<String>,
}

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind3dm {
    Mesh,
    Curve,
    Instance,
    /// anything else: ignored, as the JavaScript ignores a kind it does not know
    Other,
}

/// One item of a scene (a mesh, a curve or a block placement).
#[derive(Clone, Debug)]
pub struct Item3dm {
    pub kind: Kind3dm,
    pub name: Option<String>,
    /// the layer's index; below 0 or past the list: none
    pub layer: i64,
    pub hidden: bool,
    pub user_text: Vec<UserText>,
    pub positions: Vec<f64>,
    pub indices: Vec<f64>,
    pub colors: Option<Vec<f64>>,
    pub uvs: Option<Vec<f64>>,
    pub normals: Option<Vec<f64>>,
    pub tri_face: Option<Vec<f64>>,
    pub color: Option<String>,
    pub pts: Vec<[f64; 3]>,
    pub block: String,
    pub xform: Vec<f64>,
}

impl Item3dm {
    pub fn new(kind: Kind3dm) -> Self {
        Item3dm {
            kind,
            name: None,
            layer: -1,
            hidden: false,
            user_text: Vec::new(),
            positions: Vec::new(),
            indices: Vec::new(),
            colors: None,
            uvs: None,
            normals: None,
            tri_face: None,
            color: None,
            pts: Vec::new(),
            block: String::new(),
            xform: Vec::new(),
        }
    }
}

/// A block definition.
#[derive(Clone, Debug)]
pub struct Block3dm {
    pub name: String,
    pub items: Vec<Item3dm>,
}

/// cc-3dm's scene (`open3dm`).
#[derive(Clone, Debug)]
pub struct Scene3dm {
    pub metres: f64,
    pub layers: Vec<Layer3dm>,
    pub items: Vec<Item3dm>,
    /// the blocks by id (the id as the item's `block` names it)
    pub blocks: Vec<(String, Block3dm)>,
    pub cached: f64,
    /// the counts of faces cc-3dm tessellated itself, by kind
    pub ours: Vec<f64>,
    pub notes: Vec<(String, Vec<(String, String)>)>,
}

/// `read3dmFile(bytes)`: cc-3dm's `open3dm` (`io/3dm/*.js`, in `dm3_read`) as the scene the importer takes; the error is the
/// reader's message.
pub fn read_3dm_file(bytes: &[u8]) -> Result<Scene3dm, String> {
    crate::dm3_read::open_3dm(bytes, None, crate::dm3_read::SceneOpts::default()).map(|s| s.to_scene3dm()).map_err(|e| e.message)
}

/// `cleanName(s, d)`: control characters to spaces, trimmed, 120 characters; `d` when nothing is left.
fn clean(s: &str, d: Option<&str>) -> Option<String> {
    let cleaned: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let cut = js::slice16(js::trim(&cleaned), 120);
    if cut.is_empty() { d.map(str::to_string) } else { Some(cut) }
}
fn clean_or(s: &str, d: &str) -> String {
    clean(s, Some(d)).unwrap_or_default()
}

/// The file's row-major matrix as a ModelCraft column-major one, with the translation in metres.
fn placement(x: &[f64], k: f64) -> [f64; 16] {
    let mut m = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            m[c * 4 + r] = x.get(r * 4 + c).copied().unwrap_or(f64::NAN);
        }
    }
    m[12] *= k;
    m[13] *= k;
    m[14] *= k;
    m
}

fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u64 as u32) as i32
}

fn fill_layer(mesh: &mut Mesh, name: &str, size: usize, set: impl Fn(&mut [f64])) {
    if mesh.add_attr(name, Domain::Corner, size, AttrType::F32, 0.0).is_ok() {
        if let Some(l) = mesh.layers.iter_mut().find(|l| l.name == name) {
            set(&mut l.data);
        }
    }
}

fn build_mesh(it: &Item3dm, k: f64) -> Option<Mesh> {
    let nv = it.positions.len() / 3;
    let pts: Vec<f64> = it.positions.iter().take(nv * 3).map(|p| p * k).collect();
    let nt = it.indices.len() / 3;
    let mut mesh = Mesh::new();
    let idx: Vec<i32> = it.indices.iter().map(|x| to_int32(*x)).collect();
    let bk = mesh.bulk(&pts, nv, &vec![3; nt], &idx).ok()?;
    let corner = |c: usize| bk.corner_of.get(c).copied().filter(|h| *h >= 0).map(|h| h as usize);
    let vert = |c: usize| it.indices.get(c).copied().filter(|v| *v >= 0.0 && v.fract() == 0.0).map(|v| v as usize);
    let at = |a: &[f64], i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    if let Some(colors) = &it.colors {
        fill_layer(&mut mesh, "color", 4, |d| {
            for c in 0..it.indices.len() {
                let (Some(h), Some(v)) = (corner(c), vert(c)) else { continue };
                for q in 0..4 {
                    if let Some(s) = d.get_mut(h * 4 + q) {
                        *s = at(colors, v * 4 + q);
                    }
                }
            }
        });
    }
    if let Some(uvs) = &it.uvs {
        fill_layer(&mut mesh, "uv", 2, |d| {
            for c in 0..it.indices.len() {
                let (Some(h), Some(v)) = (corner(c), vert(c)) else { continue };
                for q in 0..2 {
                    if let Some(s) = d.get_mut(h * 2 + q) {
                        *s = at(uvs, v * 2 + q);
                    }
                }
            }
        });
    }
    if let Some(color) = it.color.as_deref().filter(|c| !c.is_empty()) {
        if let Ok(p) = mesh.paint_index(color) {
            for f in 0..nt {
                if let Some(fo) = bk.face_of.get(f).copied().filter(|x| *x >= 0) {
                    mesh.set_face_mat(fo, p);
                }
            }
        }
    }
    if let Some(tri_face) = &it.tri_face {
        let mut smooth = vec![0.0; mesh.nf + 1];
        for f in 0..nt {
            if let Some(fo) = bk.face_of.get(f).copied().filter(|x| *x >= 0) {
                if let Some(s) = smooth.get_mut(fo as usize) {
                    *s = f64::from(to_int32(at(tri_face, f) + 1.0));
                }
            }
        }
        mark_sharp(&mut mesh, None, Some(&smooth));
    } else if let Some(normals) = &it.normals {
        let mut n = vec![0.0; mesh.nh * 3];
        for c in 0..it.indices.len() {
            let (Some(h), Some(v)) = (corner(c), vert(c)) else { continue };
            for q in 0..3 {
                if let Some(s) = n.get_mut(h * 3 + q) {
                    *s = at(normals, v * 3 + q);
                }
            }
        }
        mark_sharp(&mut mesh, Some(&n), None);
    } else {
        mark_sharp(&mut mesh, None, None);
    }
    Some(mesh)
}

/// What `import3dm` returns.
#[derive(Clone, Debug)]
pub struct Imported3dm {
    pub def: String,
    pub report: Map<String, Value>,
}

/// The curves of one layer and hidden flag: the key, the first item and the pieces.
type CurveGroup = (String, usize, Vec<[[f64; 3]; 2]>);

struct Imp<'a> {
    scene: &'a Scene3dm,
    k: f64,
    meshes: f64,
    faces: f64,
    curves: f64,
    components: f64,
    placements: f64,
    tags: f64,
    hidden: f64,
    user_text: f64,
    skipped: Map<String, Value>,
    tag_of: Vec<(i64, Option<String>)>,
    comp_of: Vec<(String, String)>,
    building: Vec<String>,
}

impl Imp<'_> {
    fn tag(&mut self, model: &mut Model, li: i64) -> Option<String> {
        if li < 0 || li as usize >= self.scene.layers.len() {
            return None;
        }
        if let Some((_, v)) = self.tag_of.iter().find(|(k, _)| *k == li) {
            return v.clone();
        }
        let l = &self.scene.layers[li as usize];
        let nm = clean(&l.name, None);
        let mut out = None;
        if let Some(nm) = nm.filter(|n| !n.is_empty()) {
            if model.tags.len() < 1000 {
                match model.tag(&nm) {
                    Some(i) => out = model.tags.get(i).map(|g| g.name.clone()),
                    None => {
                        model.tags.push(cc_m3d::model::Tag { name: nm.clone(), hidden: !l.visible });
                        out = Some(nm);
                        self.tags += 1.0;
                    }
                }
            }
        }
        self.tag_of.push((li, out.clone()));
        out
    }

    fn mark(&mut self, model: &mut Model, def: &str, iid: f64, it: &Item3dm) {
        let tg = self.tag(model, it.layer);
        let Some(inst) = model.def_mut(def).and_then(|d| d.insts.get_mut(iid)) else { return };
        if let Some(n) = it.name.as_deref().filter(|n| !n.is_empty()) {
            inst.name = Some(clean_or(n, "")).filter(|n| !n.is_empty());
        }
        if let Some(tg) = tg {
            inst.tag = Some(tg);
        }
        if it.hidden {
            inst.hidden = true;
            self.hidden += 1.0;
        }
        if !it.user_text.is_empty() {
            self.user_text += 1.0;
        }
    }

    fn component(&mut self, model: &mut Model, id: &str, depth: usize) -> Option<String> {
        if let Some((_, d)) = self.comp_of.iter().find(|(k, _)| k == id) {
            return Some(d.clone());
        }
        let scene = self.scene;
        let (_, b) = scene.blocks.iter().find(|(k, _)| k == id)?;
        if self.building.iter().any(|x| x == id) || depth > MAX_DEPTH {
            return None;
        }
        self.building.push(id.to_string());
        let def = model.new_def("component", Some(&clean_or(&b.name, &t("ccdm.app.block", &[]))));
        self.fill(model, &def, &b.items, depth + 1);
        self.building.retain(|x| x != id);
        self.comp_of.push((id.to_string(), def.clone()));
        self.components += 1.0;
        Some(def)
    }

    fn put(model: &mut Model, def: &str, child: &str, m: &[f64; 16]) -> f64 {
        match model.def_mut(def) {
            Some(d) => cc_m3d::model::place(d, child, m),
            None => f64::NAN,
        }
    }

    fn fill(&mut self, model: &mut Model, def: &str, items: &[Item3dm], depth: usize) {
        let mut curves: Vec<CurveGroup> = Vec::new();
        for (n, it) in items.iter().enumerate() {
            match it.kind {
                Kind3dm::Mesh => {
                    let Some(mesh) = build_mesh(it, self.k) else { continue };
                    let fc = mesh.face_count();
                    if fc == 0 {
                        continue;
                    }
                    let md = model.new_mesh_def(mesh, Some(&clean_or(it.name.as_deref().unwrap_or(""), &t("ccdm.app.object", &[]))));
                    let iid = Self::put(model, def, &md, &IDENT);
                    self.mark(model, def, iid, it);
                    self.meshes += 1.0;
                    self.faces += fc as f64;
                }
                Kind3dm::Curve => {
                    let key = format!("{}|{}", it.layer, i32::from(it.hidden));
                    let gi = match curves.iter().position(|(k, _, _)| *k == key) {
                        Some(i) => i,
                        None => {
                            curves.push((key, n, Vec::new()));
                            curves.len() - 1
                        }
                    };
                    for w in it.pts.windows(2) {
                        let a = [w[0][0] * self.k, w[0][1] * self.k, w[0][2] * self.k];
                        let b = [w[1][0] * self.k, w[1][1] * self.k, w[1][2] * self.k];
                        if a[0] != b[0] || a[1] != b[1] || a[2] != b[2] {
                            curves[gi].2.push([a, b]);
                        }
                    }
                    self.curves += 1.0;
                }
                Kind3dm::Instance => {
                    let Some(c) = self.component(model, &it.block, depth) else {
                        skip_into(&mut self.skipped, &t("ccdm.app.no_block", &[]), 1.0);
                        continue;
                    };
                    let iid = Self::put(model, def, &c, &placement(&it.xform, self.k));
                    self.mark(model, def, iid, it);
                    self.placements += 1.0;
                }
                Kind3dm::Other => {}
            }
        }
        let scene = self.scene;
        for (_, n, segs) in curves {
            if segs.is_empty() {
                continue;
            }
            let Some(it) = items.get(n) else { continue };
            let layer = if it.layer >= 0 { scene.layers.get(it.layer as usize) } else { None };
            let name = match layer {
                Some(l) => t("ccdm.app.curves_on", &[("layer", &clean_or(&l.name, ""))]),
                None => t("ccdm.app.curves", &[]),
            };
            let vals: Vec<Value> = segs.iter().map(|s| Value::from(vec![Value::from(s[0].to_vec()), Value::from(s[1].to_vec())])).collect();
            let ed = cc_m3d::mesh::edges_def(model, &vals, Some(&name));
            let iid = Self::put(model, def, &ed, &IDENT);
            let mut marker = Item3dm::new(Kind3dm::Other);
            marker.layer = it.layer;
            marker.hidden = it.hidden;
            self.mark(model, def, iid, &marker);
        }
    }
}

/// `import3dm(model, scene, name)` → the group named after the file (not placed) and the report.
pub fn import_3dm(model: &mut Model, scene: &Scene3dm, name: &str) -> Imported3dm {
    let k = if scene.metres > 0.0 && scene.metres.is_finite() { scene.metres } else { 0.001 };
    let top = model.new_def("group", Some(&clean_or(name, &t("ccdm.app.default", &[]))));
    let mut imp = Imp {
        scene,
        k,
        meshes: 0.0,
        faces: 0.0,
        curves: 0.0,
        components: 0.0,
        placements: 0.0,
        tags: 0.0,
        hidden: 0.0,
        user_text: 0.0,
        skipped: Map::new(),
        tag_of: Vec::new(),
        comp_of: Vec::new(),
        building: Vec::new(),
    };
    imp.fill(model, &top, &scene.items, 0);
    let mut r = Map::new();
    let num = |x: f64| Value::from(x);
    r.insert("meshes".into(), num(imp.meshes));
    r.insert("faces".into(), num(imp.faces));
    r.insert("curves".into(), num(imp.curves));
    r.insert("components".into(), num(imp.components));
    r.insert("placements".into(), num(imp.placements));
    r.insert("tags".into(), num(imp.tags));
    r.insert("hidden".into(), num(imp.hidden));
    r.insert("userText".into(), num(imp.user_text));
    r.insert("cached".into(), num(scene.cached));
    r.insert("ours".into(), num(scene.ours.iter().sum()));
    r.insert("notes".into(), Value::from(scene.notes.iter().map(|(k, v)| Value::from(msg(k, v))).collect::<Vec<_>>()));
    r.insert("skipped".into(), Value::Object(imp.skipped));
    Imported3dm { def: top, report: r }
}

/// The status line after an import (the app prints it): `importMessage(file, report)`.
pub fn import_message(file: &str, r: &Map<String, Value>) -> String {
    let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let s = |k: &str| js::num_str(n(k));
    let mut parts = vec![t(
        "ccdm.app.done",
        &[
            ("file", file),
            ("meshes", &s("meshes")),
            ("faces", &s("faces")),
            ("curves", &s("curves")),
            ("placements", &s("placements")),
            ("tags", &s("tags")),
        ],
    )];
    if js::truthy(n("userText")) {
        parts.push(t("ccdm.app.user_text", &[("n", &s("userText"))]));
    }
    if js::truthy(n("cached")) || js::truthy(n("ours")) {
        parts.push(t("ccdm.app.sources", &[("cached", &s("cached")), ("ours", &s("ours"))]));
    }
    let notes: Vec<String> = r
        .get("notes")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if !notes.is_empty() {
        parts.push(t("ccdm.app.notes", &[("notes", &notes.join(" "))]));
    }
    parts.join(" ")
}
