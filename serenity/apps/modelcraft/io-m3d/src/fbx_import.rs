//! io/fbx-import.js: an FBX node tree (`fbx_parse`) into ModelCraft (0.7 XF.6).
//!
//! `read_fbx_scene(tree, resolve)` builds the scene (objects by id, their links, the file's axes and unit, the pictures
//! of textures: embedded, else from the files given with the `.fbx`); `import_fbx(model, scene, name)` makes a group
//! (not placed) with a mesh definition per geometry, a group or placement per model, paints from the materials, lamps
//! from lights, scenes from cameras and a skin's four strongest clusters per control point.
//!
//! The JavaScript's `readFbxScene` is async only because `resolve` is; here `resolve` is a plain function. Where the JS
//! sets `def.maps` (a mesh definition's normal / occlusion pictures) the maps come back in [`FbxImported::maps`] as the glTF
//! importer does, because `cc_m3d::def::Def` has no such field. A geometry's arrays must be arrays (the JavaScript would
//! read `.length` of whatever it found; a node with a number there is left out here as a mesh without vertices).

use std::collections::HashMap;

use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh};
use cc_m3d::paint::{image_paint, to_base64};
use cc_m3d::vec::{IDENT, M4, P3, apply, apply_dir, invert, len, mmul, norm};
use serde_json::{Map, Value, json};

use crate::fbx_parse::{FbxError, Node, Prop, Tree, bad, child, kids};
use crate::formats_small::{FbxAxes, axis_matrix, map_slot};
use crate::gltf_read::sniff_image;
use crate::i18n::t;
use crate::jsx::base64_node;
use crate::meshimp::mark_sharp;
use crate::pbr::fbx_to_open_pbr;
use crate::tga::tga_to_png;
use crate::util::skip as skip_into;

const MAX_DEPTH: usize = 128;

/// An error of `import_fbx`: the file's own (`fbx.damaged`) or the model's (a lamp it refuses).
#[derive(Clone, Debug, PartialEq)]
pub enum FbxImportError {
    Fbx(FbxError),
    Model(cc_m3d::Error),
}

impl std::fmt::Display for FbxImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FbxImportError::Fbx(e) => e.fmt(f),
            FbxImportError::Model(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for FbxImportError {}
impl From<FbxError> for FbxImportError {
    fn from(e: FbxError) -> Self {
        FbxImportError::Fbx(e)
    }
}
impl From<cc_m3d::Error> for FbxImportError {
    fn from(e: cc_m3d::Error) -> Self {
        FbxImportError::Model(e)
    }
}

/// The picture of a `Video` object.
#[derive(Clone, Debug, PartialEq)]
pub struct FbxImage {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// One object of the file: its Properties70 over its type's template, its links.
#[derive(Clone, Debug, Default)]
pub struct FbxObject {
    pub id: String,
    pub ty: String,
    pub name: String,
    pub sub: String,
    pub node: Option<Node>,
    pub props: HashMap<String, Vec<Prop>>,
    /// objects connected `OO` to this one (indices into `FbxScene::objects`)
    pub children: Vec<usize>,
    /// (object, property) links of `OP` connections
    pub links: Vec<(usize, String)>,
    pub image: Option<FbxImage>,
}

#[derive(Clone, Debug)]
pub struct FbxScene {
    pub objects: Vec<FbxObject>,
    pub root: usize,
    pub settings: FbxAxes,
    pub version: f64,
    pub binary: bool,
    pub notes: Vec<(String, f64)>,
}

/// `props70(node)`: Properties70 (or Properties60) → name → the values after the type fields.
pub fn props70(node: Option<&Node>) -> HashMap<String, Vec<Prop>> {
    let mut out = HashMap::new();
    let p = child(node, "Properties70").or_else(|| child(node, "Properties60"));
    for c in p.map_or(&[][..], |p| &p.children[..]) {
        if c.name == "P" || c.name == "Property" {
            if let Some(Prop::Str(k)) = c.props.first() {
                let from = if c.name == "P" { 4 } else { 3 };
                out.insert(k.clone(), c.props.iter().skip(from).cloned().collect());
            }
        }
    }
    out
}

fn id_of(p: Option<&Prop>) -> String {
    p.map_or_else(|| "undefined".to_string(), Prop::to_js_string)
}

/// `/^[A-Za-z]+::/` removed.
fn strip_class(s: &str) -> &str {
    let n = s.bytes().take_while(u8::is_ascii_alphabetic).count();
    if n > 0 && s[n..].starts_with("::") { &s[n + 2..] } else { s }
}

/// What `readFbxScene` asks for a texture file by name: its bytes, or none.
pub type Resolver<'a> = dyn FnMut(&str) -> Option<Vec<u8>> + 'a;

/// `readFbxScene(tree, { resolve })`.
pub fn read_fbx_scene(mut tree: Tree, mut resolve: Option<&mut Resolver<'_>>) -> Result<FbxScene, FbxError> {
    if tree.version != 0.0 && tree.version < 7000.0 {
        return Err(FbxError::new("unsupported", t("fbx.version", &[("version", &js::num_str(tree.version))])));
    }
    let mut templates: HashMap<String, HashMap<String, Vec<Prop>>> = HashMap::new();
    for ot in kids(child(Some(&tree.root), "Definitions"), "ObjectType") {
        if let Some(pt) = child(Some(ot), "PropertyTemplate") {
            templates.insert(ot.props.first().map_or_else(|| "undefined".into(), Prop::to_js_string), props70(Some(pt)));
        }
    }
    let mut objects: Vec<FbxObject> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let obj_nodes: Vec<Node> =
        tree.root.children.iter_mut().find(|c| c.name == "Objects").map(|o| std::mem::take(&mut o.children)).unwrap_or_default();
    for n in obj_nodes {
        let id = id_of(n.props.first());
        let full = match n.props.get(1) {
            Some(Prop::Str(s)) => s.as_str(),
            _ => "",
        };
        let name = if full.contains("\u{0}\u{1}") {
            full.split("\u{0}\u{1}").next().unwrap_or("").to_string()
        } else {
            strip_class(full).to_string()
        };
        let sub = n.props.get(2).map_or_else(String::new, Prop::to_js_string);
        let mut props = templates.get(&n.name).cloned().unwrap_or_default();
        props.extend(props70(Some(&n)));
        let o = FbxObject { id: id.clone(), ty: n.name.clone(), name, sub, node: Some(n), props, ..FbxObject::default() };
        match index.get(&id) {
            Some(&i) => objects[i] = o,
            None => {
                index.insert(id, objects.len());
                objects.push(o);
            }
        }
    }
    let root_obj = FbxObject { id: "0".into(), ty: "Root".into(), ..FbxObject::default() };
    let root = match index.get("0") {
        Some(&i) => {
            objects[i] = root_obj;
            i
        }
        None => {
            index.insert("0".into(), objects.len());
            objects.push(root_obj);
            objects.len() - 1
        }
    };
    for c in child(Some(&tree.root), "Connections").map_or(&[][..], |c| &c.children[..]) {
        if c.name != "C" && c.name != "Connect" {
            continue;
        }
        let kind = c.props.first();
        let a = index.get(&id_of(c.props.get(1))).copied();
        let b = index.get(&id_of(c.props.get(2))).copied();
        let (Some(a), Some(b)) = (a, b) else { continue };
        if a == b {
            continue;
        }
        match kind {
            Some(Prop::Str(k)) if k == "OO" => objects[b].children.push(a),
            Some(Prop::Str(k)) if k == "OP" => {
                let prop = c.props.get(3).map_or_else(String::new, Prop::to_js_string);
                objects[b].links.push((a, prop));
            }
            _ => {}
        }
    }
    let gs = props70(child(Some(&tree.root), "GlobalSettings"));
    let ax = |k: &str, d: f64| -> f64 {
        match gs.get(k).and_then(|v| v.first()) {
            Some(Prop::Num(x)) => *x,
            _ => d,
        }
    };
    let settings = FbxAxes {
        up: ax("UpAxis", 1.0),
        up_sign: ax("UpAxisSign", 1.0),
        front: ax("FrontAxis", 2.0),
        front_sign: ax("FrontAxisSign", 1.0),
        coord: ax("CoordAxis", 0.0),
        coord_sign: ax("CoordAxisSign", 1.0),
        unit: ax("UnitScaleFactor", 1.0),
    };
    // textures' pictures: embedded, else from the files given with the .fbx
    let mut notes: Vec<(String, f64)> = Vec::new();
    for o in objects.iter_mut() {
        if o.ty != "Video" {
            continue;
        }
        let node = o.node.as_ref();
        let content = child(node, "Content")
            .and_then(|c| c.props.iter().find(|x| matches!(x, Prop::Raw(_)) || matches!(x, Prop::Str(s) if s.encode_utf16().count() > 16)));
        let mut bytes: Option<Vec<u8>> = match content {
            Some(Prop::Raw(r)) => Some(r.clone()),
            Some(Prop::Str(s)) => Some(base64_node(s)),
            _ => None,
        };
        let first_text = |name: &str| -> String {
            match child(node, name).and_then(|c| c.props.first()) {
                Some(p) if truthy_prop(p) => p.to_js_string(),
                _ => String::new(),
            }
        };
        let mut fname = first_text("RelativeFilename");
        if fname.is_empty() {
            fname = first_text("Filename");
        }
        if fname.is_empty() {
            fname = first_text("FileName");
        }
        if fname.is_empty() {
            if let Some(p) = o.props.get("RelPath").and_then(|v| v.first()).filter(|p| truthy_prop(p)) {
                fname = p.to_js_string();
            }
        }
        let fname = fname.rsplit(['\\', '/']).next().unwrap_or("").to_string();
        let is_tga = fname.len() >= 4 && fname[fname.len() - 4..].eq_ignore_ascii_case(".tga");
        if bytes.as_ref().is_some_and(|b| sniff_image(b).is_none()) && is_tga {
            bytes = bytes.as_deref().and_then(tga_to_png);
        }
        if bytes.as_ref().is_none_or(|b| sniff_image(b).is_none()) {
            bytes = if !fname.is_empty() { resolve.as_mut().and_then(|r| r(&fname)) } else { None };
            if bytes.as_ref().is_some_and(|b| sniff_image(b).is_none()) && is_tga {
                bytes = bytes.as_deref().and_then(tga_to_png);
            }
            if bytes.is_none() && !fname.is_empty() {
                let k = t("fbx.note.no_texture", &[]);
                match notes.iter_mut().find(|(n, _)| *n == k) {
                    Some(e) => e.1 += 1.0,
                    None => notes.push((k, 1.0)),
                }
            }
        }
        let mime = bytes.as_deref().and_then(sniff_image);
        o.image = match (bytes, mime) {
            (Some(b), Some(m)) if m != "image/ktx2" => {
                Some(FbxImage { name: if o.name.is_empty() { "texture".into() } else { o.name.clone() }, mime: m, bytes: b })
            }
            _ => None,
        };
    }
    Ok(FbxScene { objects, root, settings, version: tree.version, binary: tree.binary, notes })
}

fn truthy_prop(p: &Prop) -> bool {
    match p {
        Prop::Num(v) => js::truthy(*v),
        Prop::Bool(b) => *b,
        Prop::Str(s) => !s.is_empty(),
        Prop::Raw(_) | Prop::Arr(_) => true,
    }
}

// ------------------------------------------------------------------------------------------------- matrices

const D2R: f64 = std::f64::consts::PI / 180.0;

fn tm(v: P3) -> M4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, v[0], v[1], v[2], 1.0]
}
fn sm(v: P3) -> M4 {
    [v[0], 0.0, 0.0, 0.0, 0.0, v[1], 0.0, 0.0, 0.0, 0.0, v[2], 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn rx(a: f64) -> M4 {
    let (c, s) = ((a * D2R).jcos(), (a * D2R).jsin());
    [1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0]
}
fn rz(a: f64) -> M4 {
    let (c, s) = ((a * D2R).jcos(), (a * D2R).jsin());
    [c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}
use crate::formats_small::ry;

/// `euler(v, order)`: angles in degrees in a RotationOrder ("XYZ" turns about X first, then Y, then Z).
pub fn euler(v: P3, order: f64) -> M4 {
    let (x, y, z) = (rx(v[0]), ry(v[1]), rz(v[2]));
    let seq: [&M4; 3] = if order == 0.0 {
        [&z, &y, &x]
    } else if order == 1.0 {
        [&y, &z, &x]
    } else if order == 2.0 {
        [&x, &z, &y]
    } else if order == 3.0 {
        [&z, &x, &y]
    } else if order == 4.0 {
        [&y, &x, &z]
    } else if order == 5.0 {
        [&x, &y, &z]
    } else {
        [&z, &y, &x]
    };
    mmul(seq[0], &mmul(seq[1], seq[2]))
}

type Props = HashMap<String, Vec<Prop>>;

/// `vec3(p, k, d)`: three finite numbers, else the default.
pub fn vec3(p: &Props, k: &str, d: Option<P3>) -> Option<P3> {
    if let Some(a) = p.get(k) {
        if a.len() >= 3 {
            let g = |i: usize| match &a[i] {
                Prop::Num(x) if x.is_finite() => Some(*x),
                _ => None,
            };
            if let (Some(x), Some(y), Some(z)) = (g(0), g(1), g(2)) {
                return Some([x, y, z]);
            }
        }
    }
    d
}

/// `num(p, k, d)`: the first value when it is a finite number, else the default.
pub fn num(p: &Props, k: &str, d: f64) -> f64 {
    match p.get(k).and_then(|a| a.first()) {
        Some(Prop::Num(x)) if x.is_finite() => *x,
        _ => d,
    }
}

fn v3(p: &Props, k: &str, d: P3) -> P3 {
    vec3(p, k, Some(d)).unwrap_or(d)
}

fn neg3(v: P3) -> P3 {
    [-v[0], -v[1], -v[2]]
}

/// `localMatrix(p)`.
pub fn local_matrix(p: &Props) -> M4 {
    let order = num(p, "RotationOrder", 0.0);
    let rp = v3(p, "RotationPivot", [0.0; 3]);
    let sp = v3(p, "ScalingPivot", [0.0; 3]);
    let parts = [
        tm(v3(p, "Lcl Translation", [0.0; 3])),
        tm(v3(p, "RotationOffset", [0.0; 3])),
        tm(rp),
        euler(v3(p, "PreRotation", [0.0; 3]), 0.0),
        euler(v3(p, "Lcl Rotation", [0.0; 3]), order),
        invert(&euler(v3(p, "PostRotation", [0.0; 3]), 0.0)),
        tm(neg3(rp)),
        tm(v3(p, "ScalingOffset", [0.0; 3])),
        tm(sp),
        sm(v3(p, "Lcl Scaling", [1.0; 3])),
        tm(neg3(sp)),
    ];
    parts.iter().fold(IDENT, |m, q| mmul(&m, q))
}

/// `geometricMatrix(p)`: the geometric transform (applies to a model's geometry only).
pub fn geometric_matrix(p: &Props) -> M4 {
    mmul(
        &tm(v3(p, "GeometricTranslation", [0.0; 3])),
        &mmul(&euler(v3(p, "GeometricRotation", [0.0; 3]), 0.0), &sm(v3(p, "GeometricScaling", [1.0; 3]))),
    )
}

fn det(m: &M4) -> f64 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2])
}

// ------------------------------------------------------------------------------------------------- import

/// What `importFbx` returns: the group (not placed), its report, and the pictures each mesh definition keeps.
#[derive(Clone, Debug)]
pub struct FbxImported {
    pub def: String,
    pub report: Map<String, Value>,
    /// (mesh definition id, `{normal?, occlusion?, set?}`): `def.maps` of 0.14 MW.596
    pub maps: Vec<(String, Map<String, Value>)>,
}

/// `cleanName(s, d)` of fbx-import.js.
pub fn clean_name(s: &str, d: Option<&str>) -> String {
    let dflt = d.filter(|x| !x.is_empty());
    let pick = if !s.is_empty() { s } else { dflt.unwrap_or("FBX import") };
    let cleaned: String = pick.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let cut = js::slice16(js::trim(strip_class(&cleaned)), 120);
    if !cut.is_empty() { cut } else { dflt.unwrap_or("FBX import").to_string() }
}

fn hex2(v: f64) -> String {
    let r = js::round(v);
    if r.is_nan() { "NaN".into() } else { format!("{:02x}", r as i64) }
}

fn props_value(p: &Props) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in p {
        let a: Vec<Value> = v
            .iter()
            .map(|x| match x {
                Prop::Num(n) => json!(n),
                Prop::Str(s) => json!(s),
                Prop::Bool(b) => json!(b),
                _ => Value::Null,
            })
            .collect();
        m.insert(k.clone(), Value::Array(a));
    }
    m
}

struct Cx<'a> {
    scene: &'a FbxScene,
    a: M4,
    ai: M4,
    report: Map<String, Value>,
    counts: Counts,
    img_ids: HashMap<String, Option<String>>,
    paint_of: HashMap<usize, String>,
    mesh_of: HashMap<String, Option<String>>,
    uses: Vec<(String, f64)>,
    seen: usize,
    maps: Vec<(String, Map<String, Value>)>,
    materials: Vec<Value>,
}

#[derive(Default)]
struct Counts {
    meshes: f64,
    faces: f64,
    vertices: f64,
    groups: f64,
    textures: f64,
    lights: f64,
    cameras: f64,
    skins: f64,
}

impl Cx<'_> {
    fn skip(&mut self, k: &str, n: f64) {
        let mut sk = match self.report.remove("skipped") {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        skip_into(&mut sk, k, n);
        self.report.insert("skipped".into(), Value::Object(sk));
    }
    fn conj(&self, m: &M4) -> M4 {
        mmul(&self.a, &mmul(m, &self.ai))
    }
    fn image_for(&mut self, model: &mut Model, video: usize, avg: Option<&str>) -> Option<String> {
        let vid = &self.scene.objects[video];
        if let Some(v) = self.img_ids.get(&vid.id) {
            return v.clone();
        }
        let id = vid.image.as_ref().and_then(|im| match model.add_image(&im.name, im.mime, &to_base64(&im.bytes), avg) {
            Ok(id) => {
                self.counts.textures += 1.0;
                Some(id)
            }
            Err(_) => None,
        });
        self.img_ids.insert(vid.id.clone(), id.clone());
        id
    }
    fn video_of(&self, texture: usize) -> Option<usize> {
        self.scene.objects[texture]
            .children
            .iter()
            .copied()
            .find(|c| self.scene.objects[*c].ty == "Video" && self.scene.objects[*c].image.is_some())
    }

    fn material_paint(&mut self, model: &mut Model, mat: usize) -> String {
        if let Some(p) = self.paint_of.get(&mat) {
            return p.clone();
        }
        let scene = self.scene;
        let m = &scene.objects[mat];
        let p = &m.props;
        let col = vec3(p, "DiffuseColor", vec3(p, "Diffuse", None)).or_else(|| vec3(p, "Maya|baseColor", None)).unwrap_or([0.8, 0.8, 0.8]);
        let mut hex = String::from("#");
        for c in col {
            hex.push_str(&hex2(js::round(js::min(1.0, js::max(0.0, c)).jpow(1.0 / 2.2) * 255.0)));
        }
        let mut paint = hex.clone();
        let is_tex = |l: &(usize, String)| scene.objects[l.0].ty == "Texture";
        let link = m
            .links
            .iter()
            .find(|l| {
                let lp = l.1.to_ascii_lowercase();
                (lp.contains("diffuse") || lp.contains("basecolor") || lp.contains("base_color")) && is_tex(l)
            })
            .or_else(|| m.links.iter().find(|l| is_tex(l) && map_slot(&l.1).is_none() && !l.1.to_ascii_lowercase().contains("bump")));
        let video = link.and_then(|l| self.video_of(l.0));
        if let Some(v) = video {
            let id = self.image_for(model, v, Some(&hex));
            if let Some(id) = id {
                paint = image_paint(&id, &[1.0, 0.0, 0.0, 0.0], &[0.0, 1.0, 0.0, 0.0], Some(&hex));
            }
        }
        let extra: Vec<Value> =
            ["Maya|metalness", "Metalness", "Roughness", "Maya|specularRoughness", "TransparencyFactor", "Opacity", "NormalMap", "Bump"]
                .iter()
                .filter(|k| {
                    p.contains_key(**k)
                        && !(**k == "TransparencyFactor" && num(p, k, 0.0) == 0.0)
                        && !(**k == "Opacity" && num(p, k, 1.0) == 1.0)
                })
                .map(|k| json!(k))
                .collect();
        self.materials.push(json!({"name": m.name, "kept": if paint == hex { "colour" } else { "texture" }, "also": extra,
            "openpbr": {"params": fbx_to_open_pbr(&props_value(p))}}));
        self.paint_of.insert(mat, paint.clone());
        paint
    }

    fn maps_for(&mut self, model: &mut Model, mats: &[usize]) -> Option<Map<String, Value>> {
        let scene = self.scene;
        let mut out: Map<String, Value> = Map::new();
        for &mat in mats {
            for (tex, prop) in &scene.objects[mat].links {
                let o = &scene.objects[*tex];
                let kind = if o.ty == "Texture" { map_slot(prop) } else { None };
                let Some(kind) = kind else { continue };
                if out.contains_key(kind) {
                    continue;
                }
                let Some(video) = self.video_of(*tex) else { continue };
                let id = self.image_for(model, video, None);
                if let Some(id) = id {
                    out.insert(kind.into(), Value::String(id));
                    if matches!(o.props.get("UVSet").and_then(|v| v.first()), Some(Prop::Str(s)) if s == "LightMapUV") {
                        out.insert("set".into(), Value::String("uv.1".into()));
                    }
                }
            }
        }
        if out.contains_key("normal") || out.contains_key("occlusion") { Some(out) } else { None }
    }

    fn mesh_for(&mut self, model: &mut Model, geo: usize, model_obj: usize) -> Result<Option<String>, FbxImportError> {
        let scene = self.scene;
        let mats: Vec<usize> = scene.objects[model_obj].children.iter().copied().filter(|c| scene.objects[*c].ty == "Material").collect();
        let key = format!("{}|{}", scene.objects[geo].id, mats.iter().map(|m| scene.objects[*m].id.as_str()).collect::<Vec<_>>().join(","));
        if let Some(d) = self.mesh_of.get(&key) {
            return Ok(d.clone());
        }
        let paints: Vec<String> = mats.iter().map(|m| self.material_paint(model, *m)).collect();
        let mut skipped: Vec<(String, f64)> = Vec::new();
        let mut skins = 0.0;
        let mesh = build_mesh(scene, geo, &paints, &self.a, &mut skins, &mut |k, n| skipped.push((k.to_string(), n)))?;
        self.counts.skins += skins;
        for (k, n) in skipped {
            self.skip(&k, n);
        }
        let mut def_id = None;
        if let Some(mesh) = mesh {
            let (faces, verts) = (mesh.face_count() as f64, mesh.vertex_count() as f64);
            let has_uv1 = mesh.has_attr("uv.1");
            let id = model.new_mesh_def(mesh, Some(&clean_name(&scene.objects[model_obj].name, Some(&t("fbx.mesh", &[])))));
            if let Some(mut maps) = self.maps_for(model, &mats) {
                if maps.contains_key("set") && !has_uv1 {
                    maps.remove("set");
                }
                self.maps.push((id.clone(), maps));
            }
            self.counts.meshes += 1.0;
            self.counts.faces += faces;
            self.counts.vertices += verts;
            def_id = Some(id);
        }
        self.mesh_of.insert(key, def_id.clone());
        Ok(def_id)
    }

    fn place(&mut self, model: &mut Model, parent: &str, def: &str, m: &M4, name: Option<&str>) {
        if let Some(d) = model.def_mut(parent) {
            let iid = cc_m3d::model::place(d, def, m);
            if let Some(n) = name {
                if let Some(i) = d.insts.get_mut(iid) {
                    i.name = Some(clean_name(n, Some(&t("fbx.mesh", &[]))));
                }
            }
        }
    }
    fn count_use(&mut self, def: &str) {
        match self.uses.iter_mut().find(|(k, _)| k == def) {
            Some((_, n)) => *n += 1.0,
            None => self.uses.push((def.to_string(), 1.0)),
        }
    }

    fn visit(&mut self, model: &mut Model, o: usize, parent_def: &str, parent_world: &M4, depth: usize) -> Result<(), FbxImportError> {
        self.seen += 1;
        if depth > MAX_DEPTH || self.seen > 200_000 {
            return Ok(());
        }
        let scene = self.scene;
        let ob = &scene.objects[o];
        let local = local_matrix(&ob.props);
        let world = mmul(parent_world, &local);
        let has_vertices = |g: usize| child(scene.objects[g].node.as_ref(), "Vertices").is_some();
        let geo = ob.children.iter().copied().find(|c| {
            let g = &scene.objects[*c];
            g.ty == "Geometry" && (g.sub == "Mesh" || has_vertices(*c))
        });
        let attr = ob.children.iter().copied().find(|c| scene.objects[*c].ty == "NodeAttribute");
        if let Some(at) = attr {
            let ao = &scene.objects[at];
            if ao.sub == "Light" {
                self.add_light(model, ao, &mmul(&self.a, &world))?;
            }
            if ao.sub == "Camera" {
                self.add_camera(model, ao, &mmul(&self.a, &world));
            }
        }
        if let Some(g) = geo {
            if !has_vertices(g) {
                let kind = if scene.objects[g].sub.is_empty() { "Geometry".to_string() } else { scene.objects[g].sub.clone() };
                self.skip(&t("fbx.note.kind", &[("kind", &kind)]), 1.0);
            }
        }
        let models: Vec<usize> = ob.children.iter().copied().filter(|c| scene.objects[*c].ty == "Model").collect();
        let md = match geo {
            Some(g) => self.mesh_for(model, g, o)?,
            None => None,
        };
        let g0 = geometric_matrix(&ob.props);
        let has_geo = !g0.iter().enumerate().all(|(i, v)| (v - if i % 5 == 0 { 1.0 } else { 0.0 }).abs() < 1e-12);
        if let (Some(md), true) = (&md, models.is_empty()) {
            let m = self.conj(&if has_geo { mmul(&local, &g0) } else { local });
            self.place(model, parent_def, md, &m, Some(&ob.name));
            self.count_use(md);
            return Ok(());
        }
        if md.is_none() && models.is_empty() {
            return Ok(());
        }
        let g = model.new_def("group", Some(&clean_name(&ob.name, Some(&t("fbx.group", &[])))));
        self.counts.groups += 1.0;
        if let Some(d) = model.def_mut(parent_def) {
            let m = mmul(&self.a, &mmul(&local, &self.ai));
            cc_m3d::model::place(d, &g, &m);
        }
        if let Some(md) = &md {
            let m = self.conj(&g0);
            if let Some(d) = model.def_mut(&g) {
                cc_m3d::model::place(d, md, &m);
            }
            self.count_use(md);
        }
        for c in models {
            self.visit(model, c, &g, &world, depth + 1)?;
        }
        Ok(())
    }

    fn add_light(&mut self, model: &mut Model, attr: &FbxObject, m: &M4) -> Result<(), FbxImportError> {
        let p = &attr.props;
        let ty = num(p, "LightType", 0.0);
        if ty == 1.0 {
            self.skip(&t("fbx.note.directional", &[]), 1.0);
            return Ok(());
        }
        if ty > 2.0 {
            self.skip(&t("fbx.note.area_light", &[]), 1.0);
            return Ok(());
        }
        let c = v3(p, "Color", [1.0; 3]);
        let hex = format!(
            "#{}{}{}",
            hex2(js::round(js::min(1.0, js::max(0.0, c[0])) * 255.0)),
            hex2(js::round(js::min(1.0, js::max(0.0, c[1])) * 255.0)),
            hex2(js::round(js::min(1.0, js::max(0.0, c[2])) * 255.0))
        );
        let dir = norm(apply_dir(m, [0.0, -1.0, 0.0]));
        let pos = apply(m, [0.0, 0.0, 0.0]);
        let d = if js::truthy(len(dir)) { dir } else { [0.0, 0.0, -1.0] };
        model.add_light(&json!({"kind": if ty == 2.0 { "spot" } else { "point" }, "p": pos, "dir": d, "color": hex,
            "lumens": num(p, "Intensity", 100.0) * 8.0, "angle": num(p, "OuterAngle", num(p, "Cone angle", 45.0)), "name": attr.name}))?;
        self.counts.lights += 1.0;
        Ok(())
    }

    fn add_camera(&mut self, model: &mut Model, attr: &FbxObject, m: &M4) {
        add_camera(model, &attr.props, &attr.name, m, &mut self.counts.cameras);
    }
}

/// `addCamera(model, attr, M, report)`: a camera becomes a scene (it looks along its own +X); `cameras` counts it.
pub fn add_camera(model: &mut Model, p: &Props, name: &str, m: &M4, cameras: &mut f64) {
    let eye = apply(m, [0.0, 0.0, 0.0]);
    let fwd = norm(apply_dir(m, [1.0, 0.0, 0.0]));
    if !js::truthy(len(fwd)) {
        return;
    }
    let target = [eye[0] + fwd[0] * 10.0, eye[1] + fwd[1] * 10.0, eye[2] + fwd[2] * 10.0];
    let ortho = num(p, "CameraProjectionType", 0.0) == 1.0;
    let nm = if name.is_empty() { "Camera" } else { name };
    let cam = if ortho {
        json!({"eye": eye, "target": target, "persp": false, "height": num(p, "OrthoZoom", 1.0) * 10.0})
    } else {
        json!({"eye": eye, "target": target, "persp": true, "fov": num(p, "FieldOfViewY", num(p, "FieldOfView", 40.0))})
    };
    if let Some(s) = cc_m3d::file::clean_scene(&json!({"name": nm, "cam": cam})) {
        model.scenes.push(s);
        *cameras += 1.0;
    }
}

fn f32v(x: f64) -> f64 {
    f64::from(x as f32)
}

/// One LayerElement*: how a corner finds its values.
struct Layer<'a> {
    mapping: String,
    data: &'a [f64],
    index: Option<&'a [f64]>,
    size: usize,
}

impl<'a> Layer<'a> {
    fn of(el: Option<&'a Node>, data_name: &str, index_name: &str, size: usize) -> Option<Layer<'a>> {
        let el = el?;
        let text = |n: &str, d: &str| match child(Some(el), n).and_then(|c| c.props.first()) {
            Some(p) if truthy_prop(p) => p.to_js_string(),
            _ => d.to_string(),
        };
        let mapping = text("MappingInformationType", "ByPolygonVertex");
        let reference = text("ReferenceInformationType", "Direct");
        let data = child(Some(el), data_name)?.props.first()?.arr()?;
        let index = if reference == "IndexToDirect" || reference == "Index" {
            child(Some(el), index_name).and_then(|c| c.props.first()).and_then(Prop::arr)
        } else {
            None
        };
        Some(Layer { mapping, data, index, size })
    }
    /// The values for (file corner c, polygon f, control point v), NaN where the array is short; None for no value.
    fn at(&self, c: usize, f: usize, v: usize) -> Option<[f64; 4]> {
        let mut i = match self.mapping.as_str() {
            "ByPolygonVertex" => c as f64,
            "ByPolygon" => f as f64,
            "AllSame" => 0.0,
            _ => v as f64,
        };
        if let Some(ix) = self.index {
            i = if i >= 0.0 && i.fract() == 0.0 { ix.get(i as usize).copied()? } else { return None };
        }
        let count = self.data.len() as f64 / self.size as f64;
        if !(i >= 0.0 && i < count) {
            return None;
        }
        let start = (i * self.size as f64) as usize;
        let mut out = [f64::NAN; 4];
        for k in 0..self.size {
            if let Some(x) = self.data.get(start + k) {
                out[k] = *x;
            }
        }
        Some(out)
    }
}

fn pv(prop: Option<&Prop>) -> f64 {
    match prop {
        Some(Prop::Num(x)) => *x,
        Some(Prop::Str(s)) => js::str_num(s),
        _ => 0.0,
    }
}

#[allow(clippy::too_many_lines)]
fn build_mesh(
    scene: &FbxScene,
    geo: usize,
    paints: &[String],
    a: &M4,
    skins: &mut f64,
    skip: &mut dyn FnMut(&str, f64),
) -> Result<Option<Mesh>, FbxImportError> {
    let g = &scene.objects[geo];
    let n = g.node.as_ref();
    let vert = child(n, "Vertices").and_then(|c| c.props.first()).and_then(Prop::arr);
    let pvi = child(n, "PolygonVertexIndex").and_then(|c| c.props.first()).and_then(Prop::arr);
    let (Some(vv), Some(pvi)) = (vert, pvi) else { return Ok(None) };
    if vv.len() % 3 != 0 {
        return Ok(None);
    }
    let nv = vv.len() / 3;
    // polygons: a negative index −(i + 1) ends one
    let mut fc: Vec<i32> = Vec::new();
    let mut fi: Vec<i32> = vec![0; pvi.len()];
    let mut start = 0usize;
    for (k, &raw) in pvi.iter().enumerate() {
        let mut v = raw;
        let last = v < 0.0;
        if last {
            v = -v - 1.0;
        }
        if !(v >= 0.0 && v < nv as f64) || v.fract() != 0.0 {
            return Err(bad("a polygon corner points past the vertices").into());
        }
        fi[k] = v as i32;
        if last {
            fc.push((k + 1 - start) as i32);
            start = k + 1;
        }
    }
    if start != pvi.len() {
        skip(&t("fbx.note.open_polygon", &[]), 1.0);
    }
    let corners = start;
    let mut pts = vec![0.0; nv * 3];
    for i in 0..nv {
        let q = apply(a, [vv[i * 3], vv[i * 3 + 1], vv[i * 3 + 2]]);
        pts[i * 3] = q[0];
        pts[i * 3 + 1] = q[1];
        pts[i * 3 + 2] = q[2];
    }
    let flip = det(a) < 0.0;
    let mut order = vec![0usize; corners];
    let mut fiw = vec![0i32; corners];
    {
        let mut o = 0usize;
        let mut s0 = 0usize;
        for &cnt in &fc {
            let cnt = cnt as usize;
            for k in 0..cnt {
                let c = if flip { s0 + cnt - 1 - k } else { s0 + k };
                order[o] = c;
                fiw[o] = fi[c];
                o += 1;
            }
            s0 += cnt;
        }
    }
    let keep: Vec<bool> = fc.iter().map(|c| *c >= 3).collect();
    if keep.contains(&false) {
        skip(&t("fbx.note.small_faces", &[]), keep.iter().filter(|x| !**x).count() as f64);
    }
    let fck: Vec<i32> = fc.iter().copied().filter(|c| *c >= 3).collect();
    let mut fik: Vec<i32> = Vec::new();
    let mut ordk: Vec<usize> = Vec::new();
    let mut face_file: Vec<usize> = Vec::new();
    {
        let mut s0 = 0usize;
        for (f, &cnt) in fc.iter().enumerate() {
            let cnt = cnt as usize;
            if keep[f] {
                face_file.push(f);
                for k in 0..cnt {
                    fik.push(fiw[s0 + k]);
                    ordk.push(order[s0 + k]);
                }
            }
            s0 += cnt;
        }
    }
    if fck.is_empty() {
        return Ok(None);
    }
    let mut mesh = Mesh::new();
    let Ok(bk) = mesh.bulk(&pts, nv, &fck, &fik) else { return Ok(None) };
    if bk.dropped > 0 {
        skip(&t("fbx.note.small_faces", &[]), bk.dropped as f64);
    }
    let normal_at = Layer::of(child(n, "LayerElementNormal"), "Normals", "NormalsIndex", 3);
    let mut uv_els = kids(n, "LayerElementUV");
    js::sort_by(&mut uv_els, |x, y| pv(x.props.first()) - pv(y.props.first()));
    let uv_layers: Vec<Layer> = uv_els.iter().filter_map(|el| Layer::of(Some(el), "UV", "UVIndex", 2)).collect();
    let color_at = Layer::of(child(n, "LayerElementColor"), "Colors", "ColorIndex", 4);
    let mat_el = child(n, "LayerElementMaterial");
    let mat_mapping = match child(mat_el, "MappingInformationType").and_then(|c| c.props.first()) {
        Some(p) if truthy_prop(p) => p.to_js_string(),
        _ => "AllSame".to_string(),
    };
    let mat_data = child(mat_el, "Materials").and_then(|c| c.props.first()).and_then(Prop::arr);
    let nh = mesh.nh;
    let mut nr: Option<Vec<f64>> = normal_at.as_ref().map(|_| vec![0.0; nh * 3]);
    let mut uvs: Vec<Vec<f64>> = uv_layers.iter().map(|_| vec![0.0; nh * 2]).collect();
    let mut co: Option<Vec<f64>> = color_at.as_ref().map(|_| vec![0.0; nh * 4]);
    // file corner → polygon
    let mut poly_of = vec![0usize; pvi.len()];
    {
        let mut s0 = 0usize;
        for (f, &cnt) in fc.iter().enumerate() {
            for k in 0..cnt as usize {
                poly_of[s0 + k] = f;
            }
            s0 += cnt as usize;
        }
    }
    for k in 0..ordk.len() {
        let h = bk.corner_of.get(k).copied().unwrap_or(-1);
        if h < 0 {
            continue;
        }
        let h = h as usize;
        let c = ordk[k];
        let f = poly_of[c];
        let v = fi[c] as usize;
        if let (Some(arr), Some(l)) = (nr.as_mut(), normal_at.as_ref()) {
            if let Some(q) = l.at(c, f, v) {
                let d = norm(apply_dir(a, [q[0], q[1], q[2]]));
                for m in 0..3 {
                    arr[h * 3 + m] = f32v(d[m]);
                }
            }
        }
        for (j, l) in uv_layers.iter().enumerate() {
            if let Some(q) = l.at(c, f, v) {
                uvs[j][h * 2] = f32v(q[0]);
                uvs[j][h * 2 + 1] = f32v(q[1]);
            }
        }
        if let (Some(arr), Some(l)) = (co.as_mut(), color_at.as_ref()) {
            if let Some(q) = l.at(c, f, v) {
                for m in 0..4 {
                    arr[h * 4 + m] = f32v(q[m]);
                }
            }
        }
    }
    // paints by polygon
    for (k, &f) in face_file.iter().enumerate() {
        let mf = bk.face_of.get(k).copied().unwrap_or(-1);
        if mf < 0 {
            continue;
        }
        let mi: Option<f64> = match mat_data {
            Some(d) => (if mat_mapping == "AllSame" { d.first() } else { d.get(f) }).copied(),
            None => Some(0.0),
        };
        let pick = |i: Option<f64>| i.filter(|x| *x >= 0.0 && x.fract() == 0.0).and_then(|x| paints.get(x as usize));
        if let Some(p) = pick(mi).or_else(|| paints.first()) {
            if let Ok(pi) = mesh.paint_index(p) {
                mesh.set_face_mat(mf, pi);
            }
        }
    }
    let put = |mesh: &mut Mesh, name: &str, domain: Domain, size: usize, ty: AttrType, data: &[f64]| {
        if mesh.add_attr(name, domain, size, ty, 0.0).is_ok() {
            if let Some(l) = mesh.layers.iter_mut().find(|l| l.name == name) {
                for (d, s) in l.data.iter_mut().zip(data) {
                    *d = *s;
                }
            }
        }
    };
    if let Some(arr) = &nr {
        put(&mut mesh, "normal", Domain::Corner, 3, AttrType::F32, arr);
    }
    for (k, arr) in uvs.iter().enumerate() {
        put(&mut mesh, &if k > 0 { format!("uv.{k}") } else { "uv".to_string() }, Domain::Corner, 2, AttrType::F32, arr);
    }
    if let Some(arr) = &co {
        put(&mut mesh, "color", Domain::Corner, 4, AttrType::F32, arr);
    }
    // skin: four strongest clusters per control point
    let skin = g.children.iter().copied().find(|c| scene.objects[*c].ty == "Deformer" && scene.objects[*c].sub == "Skin");
    if let Some(sk) = skin {
        *skins += 1.0;
        let mut lists: Vec<Vec<(f64, f64)>> = vec![Vec::new(); nv];
        let clusters = scene.objects[sk]
            .children
            .iter()
            .copied()
            .filter(|c| scene.objects[*c].ty == "Deformer" || scene.objects[*c].ty == "SubDeformer");
        for (j, cl) in clusters.enumerate() {
            let cn = scene.objects[cl].node.as_ref();
            let ix = child(cn, "Indexes").and_then(|c| c.props.first()).and_then(Prop::arr);
            let w = child(cn, "Weights").and_then(|c| c.props.first()).and_then(Prop::arr);
            let (Some(ix), Some(w)) = (ix, w) else { continue };
            for k in 0..ix.len().min(w.len()) {
                if ix[k] >= 0.0 && ix[k] < nv as f64 && w[k] > 0.0 {
                    // lists[2.5] is undefined: the JavaScript's push throws a TypeError
                    if ix[k].fract() != 0.0 {
                        return Err(FbxImportError::Model(cc_m3d::Error::Type));
                    }
                    lists[ix[k] as usize].push((j as f64, w[k]));
                }
            }
        }
        let mut ja = vec![0.0; mesh.nv * 4];
        let mut wa = vec![0.0; mesh.nv * 4];
        for v in 0..nv.min(mesh.nv) {
            let mut l = std::mem::take(&mut lists[v]);
            js::sort_by(&mut l, |x, y| y.1 - x.1);
            l.truncate(4);
            let sum = js::or(l.iter().fold(0.0, |s, x| s + x.1), 1.0);
            for (k, (j, w)) in l.iter().enumerate() {
                ja[v * 4 + k] = *j;
                wa[v * 4 + k] = f32v(w / sum);
            }
        }
        put(&mut mesh, "joints", Domain::Vertex, 4, AttrType::I32, &ja);
        put(&mut mesh, "weights", Domain::Vertex, 4, AttrType::F32, &wa);
    }
    let normals: Option<Vec<f64>> = if nr.is_some() { mesh.attr_array("normal").map(<[f64]>::to_vec) } else { None };
    mark_sharp(&mut mesh, normals.as_deref(), None);
    Ok(Some(mesh))
}

/// `importFbx(model, scene, name)` → the group (not placed), the report and the pictures of the mesh definitions.
pub fn import_fbx(model: &mut Model, scene: &FbxScene, name: &str) -> Result<FbxImported, FbxImportError> {
    let a = axis_matrix(&scene.settings);
    let ai = invert(&a);
    let mut report = Map::new();
    let mut skipped = Map::new();
    for (k, n) in &scene.notes {
        skipped.insert(k.clone(), json!(n));
    }
    report.insert("skipped".into(), Value::Object(skipped));
    let mut cx = Cx {
        scene,
        a,
        ai,
        report,
        counts: Counts::default(),
        img_ids: HashMap::new(),
        paint_of: HashMap::new(),
        mesh_of: HashMap::new(),
        uses: Vec::new(),
        seen: 0,
        maps: Vec::new(),
        materials: Vec::new(),
    };
    let top = model.new_def("group", Some(&clean_name(name, None)));
    let (mut bones, mut animations) = (0.0, 0.0);
    for o in &scene.objects {
        if o.ty == "AnimationStack" {
            animations += 1.0;
        }
        if o.ty == "Model" && (o.sub == "LimbNode" || o.sub == "Limb") {
            bones += 1.0;
        }
    }
    let root_children = scene.objects[scene.root].children.clone();
    for c in root_children {
        if scene.objects[c].ty == "Model" {
            cx.visit(model, c, &top, &IDENT, 0)?;
        }
    }
    let components = cx.uses.iter().filter(|(_, n)| *n > 1.0).count() as f64;
    let c = &cx.counts;
    let skipped = cx.report.remove("skipped").unwrap_or(Value::Object(Map::new()));
    let mut r = Map::new();
    r.insert("meshes".into(), json!(c.meshes));
    r.insert("faces".into(), json!(c.faces));
    r.insert("vertices".into(), json!(c.vertices));
    r.insert("groups".into(), json!(c.groups));
    r.insert("components".into(), json!(components));
    r.insert("textures".into(), json!(c.textures));
    r.insert("lights".into(), json!(c.lights));
    r.insert("cameras".into(), json!(c.cameras));
    r.insert("skins".into(), json!(c.skins));
    r.insert("bones".into(), json!(bones));
    r.insert("animations".into(), json!(animations));
    r.insert("materials".into(), Value::Array(cx.materials));
    r.insert("skipped".into(), skipped);
    Ok(FbxImported { def: top, report: r, maps: cx.maps })
}
