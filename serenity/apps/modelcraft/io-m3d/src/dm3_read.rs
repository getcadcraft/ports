//! `io/3dm/read.js`, `io/3dm/scene.js` and `io/3dm/index.js` (cc-3dm): a `.3dm` file's tables into a plain model
//! ([`read_3dm`]), the model as a scene the apps place ([`to_scene`]: meshes, polylines and block placements in the file's
//! units, each with layer, colour and visibility, plus a report of what was read, from where, and what was not), and
//! [`open_3dm`] / [`is_3dm`]. Untrusted input: every count, offset and index is checked; one object that cannot be read
//! is left out and counted, never guessed; the whole file fails only when its outline (the start, the tables) is broken.

use std::collections::{HashMap, HashSet};

use crate::dm3_archive::{Archive, LIMITS, Limits, R, Reader, ThreeDmError, damaged, tc, too_big, unsupported};
use crate::dm3_geom::{P3, curve_ok, sample_curve, surface_ok};
use crate::dm3_import::{Block3dm, Item3dm, Kind3dm, Layer3dm, Scene3dm, UserText, msg};
use crate::dm3_objects::{Attrs, Brep, Ctx, InstanceDef, Layer, Material, Obj, Rec, UText, read_attributes, read_object, read_user_text};
use crate::dm3_tess::{Mode, Stats, TriMesh, mesh_triangles, new_stats, tessellate_brep, tessellate_extrusion};

/// `UNITS`: file units (ON::LengthUnitSystem) → (name, metres per unit).
pub fn units_of(system: u32) -> Option<(&'static str, f64)> {
    Some(match system {
        0 => ("none", 1.0),
        1 => ("um", 1e-6),
        2 => ("mm", 1e-3),
        3 => ("cm", 1e-2),
        4 => ("m", 1.0),
        5 => ("km", 1e3),
        6 => ("uin", 2.54e-8),
        7 => ("mil", 2.54e-5),
        8 => ("in", 0.0254),
        9 => ("ft", 0.3048),
        10 => ("mi", 1609.344),
        12 => ("A", 1e-10),
        13 => ("nm", 1e-9),
        14 => ("dm", 0.1),
        15 => ("dam", 10.0),
        16 => ("hm", 100.0),
        17 => ("Mm", 1e6),
        18 => ("Gm", 1e9),
        19 => ("yd", 0.9144),
        20 => ("pt", 0.0254 / 72.0),
        21 => ("pc", 0.0254 / 6.0),
        22 => ("nmi", 1852.0),
        23 => ("au", 1.495978707e11),
        24 => ("ly", 9.4607304725808e15),
        25 => ("pc", 3.0856776e16),
        _ => return None,
    })
}

/// The file's units: `{ system, name, metres }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Units {
    pub system: u32,
    pub name: String,
    pub metres: f64,
}

/// A user-text entry with where it was found (`on`: `attributes` or `geometry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UTextOn {
    pub key: String,
    pub value: String,
    pub on: &'static str,
}

/// An object of the object table.
#[derive(Clone, Debug)]
pub struct ObjRec {
    pub user_text: Vec<UTextOn>,
    pub attrs: Attrs,
    pub geom: Obj,
}

/// A note: a catalog key and its fills.
pub type Note = (String, Vec<(String, String)>);

/// What `read3dm` returns.
#[derive(Clone, Debug)]
pub struct Model3dm {
    pub version: i64,
    pub on_version: i64,
    pub application: String,
    pub units: Units,
    pub tolerance: f64,
    pub layers: Vec<Layer>,
    /// `None` is a material record that did not read
    pub materials: Vec<Option<Material>>,
    /// by id, in the order the ids first appeared
    pub blocks: Vec<InstanceDef>,
    pub objects: Vec<ObjRec>,
    /// the document's user text
    pub user_text: Vec<UText>,
    /// records of a class read as "not read yet", by kind
    pub unread: Vec<(String, u64)>,
    pub unreadable: u64,
    pub notes: Vec<Note>,
}

/// Geometry the scene builder turns into meshes or polylines (everything else is counted as not read yet).
pub const READ_KINDS: &[&str] = &[
    "mesh",
    "brep",
    "extrusion",
    "nurbsSurface",
    "planeSurface",
    "revSurface",
    "sumSurface",
    "nurbsCurve",
    "lineCurve",
    "polylineCurve",
    "arcCurve",
    "polyCurve",
    "instanceRef",
];

fn bump(list: &mut Vec<(String, u64)>, kind: &str) {
    match list.iter_mut().find(|(k, _)| k == kind) {
        Some((_, n)) => *n += 1,
        None => list.push((kind.to_string(), 1)),
    }
}

fn is_too_big(e: &ThreeDmError) -> bool {
    e.code == "too_big"
}

/// `read3dm(bytes, opts)`; `limits` are lower caps (the JavaScript's `opts.limits`).
pub fn read_3dm(bytes: &[u8], limits: Option<Limits>) -> R<Model3dm> {
    let limits = limits.unwrap_or(LIMITS);
    if (bytes.len() as f64) > limits.file_bytes {
        return Err(too_big("ccdm.too_big.count", &[("n", bytes.len().to_string())]));
    }
    let ar = Archive::new(bytes)?;
    if ar.version < 2 {
        return Err(unsupported("ccdm.unsupported.version", &[("version", ar.version.to_string())]));
    }
    let ctx = Ctx { ar: &ar, depth: 0, limits };
    let mut out = Model3dm {
        version: ar.version,
        on_version: 0,
        application: String::new(),
        units: Units { system: 2, name: "mm".into(), metres: 1e-3 },
        tolerance: 0.001,
        layers: Vec::new(),
        materials: Vec::new(),
        blocks: Vec::new(),
        objects: Vec::new(),
        user_text: Vec::new(),
        unread: Vec::new(),
        unreadable: 0,
        notes: Vec::new(),
    };
    let mut top = ar.reader();
    let mut saw_objects = false;
    while !top.at_end() {
        let c = top.chunk()?;
        if c.tc == tc::ENDOFFILE {
            break;
        }
        if c.short {
            continue;
        }
        let mut r = top.sub(&c);
        match c.tc {
            tc::PROPERTIES_TABLE => properties(&mut r, &mut out, &ar),
            tc::SETTINGS_TABLE => settings(&mut r, &mut out),
            tc::LAYER_TABLE => {
                let mut layers = Vec::new();
                table(&mut r, tc::LAYER_RECORD, &ctx, |o| {
                    if let Some(Obj::Layer(l)) = o {
                        layers.push(l);
                    }
                })?;
                out.layers.extend(layers);
            }
            tc::MATERIAL_TABLE => {
                let mut mats = Vec::new();
                table(&mut r, tc::MATERIAL_RECORD, &ctx, |o| {
                    mats.push(match o {
                        Some(Obj::Material(m)) => Some(m),
                        _ => None,
                    });
                })?;
                out.materials.extend(mats);
            }
            tc::IDEF_TABLE => {
                let mut defs = Vec::new();
                table(&mut r, tc::IDEF_RECORD, &ctx, |o| {
                    if let Some(Obj::InstanceDefinition(d)) = o {
                        if d.id.as_deref().is_some_and(|i| !i.is_empty()) {
                            defs.push(d);
                        }
                    }
                })?;
                for d in defs {
                    match out.blocks.iter_mut().find(|b| b.id == d.id) {
                        Some(slot) => *slot = d,
                        None => out.blocks.push(d),
                    }
                }
            }
            tc::USER_TABLE => {
                // a damaged user table is an extra: the file still opens
                let _ = document_text(&mut r, &mut out);
            }
            tc::OBJECT_TABLE => {
                saw_objects = true;
                object_table(&mut r, &ctx, &mut out)?;
            }
            _ => {}
        }
    }
    if !saw_objects {
        out.notes.push(("ccdm.note.no_objects".into(), Vec::new()));
    }
    // layer paths ("Parent::Child") for tags; a loop in the parents stops at the first repeat
    let mut by_id: HashMap<String, usize> = HashMap::new();
    for (i, l) in out.layers.iter().enumerate() {
        if let Some(id) = l.id.as_deref().filter(|i| !i.is_empty()) {
            by_id.insert(id.to_string(), i);
        }
    }
    let parent_of = |layers: &[Layer], i: usize| -> Option<usize> {
        layers[i].parent.as_deref().filter(|p| !p.is_empty()).and_then(|p| by_id.get(p).copied())
    };
    for i in 0..out.layers.len() {
        let mut names = vec![out.layers[i].name.clone()];
        let mut seen: HashSet<usize> = HashSet::from([i]);
        let mut p = parent_of(&out.layers, i);
        while let Some(pi) = p {
            if seen.contains(&pi) || names.len() >= limits.depth {
                break;
            }
            names.insert(0, out.layers[pi].name.clone());
            seen.insert(pi);
            p = parent_of(&out.layers, pi);
        }
        out.layers[i].path = names.join("::");
        // a layer inside a hidden parent is hidden too
        let mut q = parent_of(&out.layers, i);
        let mut seen2: HashSet<usize> = HashSet::from([i]);
        while let Some(qi) = q {
            if seen2.contains(&qi) {
                break;
            }
            if !out.layers[qi].visible {
                out.layers[i].shown_by_parent = Some(false);
            }
            seen2.insert(qi);
            q = parent_of(&out.layers, qi);
        }
    }
    Ok(out)
}

const DOCUMENT_STRINGS: &str = "06F3218E-F5EC-4F6C-B74C-14583F0ED7BC";

/// `documentText(r, out)`: the user table that holds the document's user strings; tables of other owners are left alone.
fn document_text(r: &mut Reader<'_>, out: &mut Model3dm) -> R<()> {
    let c = r.expect(tc::USER_TABLE_UUID)?;
    let mut id = r.sub(&c);
    if id.uuid()? != DOCUMENT_STRINGS {
        return Ok(());
    }
    let c = r.expect(tc::USER_RECORD)?;
    let mut rec = r.sub(&c);
    let c = rec.expect(tc::CLASS)?;
    let mut cls = rec.sub(&c);
    let u = cls.expect(tc::CLASS_UUID)?;
    cls.sub(&u);
    let d = cls.expect(tc::CLASS_DATA)?;
    cls.sub(&d);
    out.user_text = read_user_text(&mut cls);
    Ok(())
}

fn properties(r: &mut Reader<'_>, out: &mut Model3dm, ar: &Archive<'_>) {
    while !r.at_end() {
        let Ok(c) = r.chunk() else { return };
        if c.tc == tc::OPENNURBS_VERSION {
            let v = i64::from(c.value as u32);
            ar.on_version.set(v);
            out.on_version = v;
            continue;
        }
        if c.short {
            continue;
        }
        let mut s = r.sub(&c);
        if c.tc == tc::PROPERTIES_APPLICATION {
            // the program's name is a courtesy
            let _: R<()> = (|| {
                s.versioned()?;
                out.application = cc_m3d::js::slice16(&s.wstring()?, 200);
                Ok(())
            })();
        }
    }
}

fn settings(r: &mut Reader<'_>, out: &mut Model3dm) {
    while !r.at_end() {
        let Ok(c) = r.chunk() else { return };
        if c.short {
            continue;
        }
        let mut s = r.sub(&c);
        if c.tc != tc::UNITSANDTOLS {
            continue;
        }
        // on any error keep millimetres
        let _: R<()> = (|| {
            let v = s.i32()?;
            if !(100..200).contains(&v) {
                return Ok(());
            }
            let system = s.u32()?;
            let tol = s.f64()?;
            s.f64()?;
            s.f64()?;
            let (mut name, mut metres) = match units_of(system) {
                Some((n, m)) => (n.to_string(), m),
                None => ("mm".to_string(), 1e-3),
            };
            if v >= 102 {
                s.i32()?;
                s.i32()?;
                let mpu = s.f64()?;
                if system == 11 && mpu > 0.0 && mpu.is_finite() {
                    metres = mpu;
                    name = "custom".into();
                }
            } else if system == 11 {
                name = "mm".into();
                metres = 1e-3;
            }
            out.units = Units { system, name, metres };
            if tol > 0.0 && tol.is_finite() {
                out.tolerance = tol;
            }
            Ok(())
        })();
    }
}

/// A table of records, each a chunk of `rec_tc` holding one class. A record that will not read is counted and skipped.
fn table(r: &mut Reader<'_>, rec_tc: u32, ctx: &Ctx, mut take: impl FnMut(Option<Obj>)) -> R<()> {
    while !r.at_end() {
        let c = r.chunk()?;
        if c.tc == tc::ENDOFTABLE {
            break;
        }
        if c.short {
            continue;
        }
        let mut s = r.sub(&c);
        if c.tc != rec_tc {
            continue;
        }
        match read_object(&mut s, ctx) {
            Ok(o) => take(o.map(|r| r.obj)),
            Err(e) => {
                if is_too_big(&e) {
                    return Err(e);
                }
                take(None);
            }
        }
    }
    Ok(())
}

fn object_table(r: &mut Reader<'_>, ctx: &Ctx, out: &mut Model3dm) -> R<()> {
    while !r.at_end() {
        let c = r.chunk()?;
        if c.tc == tc::ENDOFTABLE {
            break;
        }
        if c.short {
            continue;
        }
        let mut s = r.sub(&c);
        if c.tc != tc::OBJECT_RECORD {
            continue;
        }
        if out.objects.len() >= ctx.limits.objects {
            return Err(too_big("ccdm.too_big.objects", &[("n", out.objects.len().to_string())]));
        }
        let got: R<(Option<Rec>, Option<Attrs>, Vec<UText>)> = (|| {
            let t = s.chunk()?;
            if t.tc != tc::OBJECT_RECORD_TYPE {
                return Err(damaged("ccdm.damaged.layout", &[("tc", "object".to_string())]));
            }
            let geom = read_object(&mut s, ctx)?;
            let mut attrs = None;
            let mut attr_text = Vec::new();
            while !s.at_end() {
                let a = s.chunk()?;
                if a.tc == tc::OBJECT_RECORD_END {
                    break;
                }
                if a.short {
                    continue;
                }
                let mut q = s.sub(&a);
                if a.tc == tc::OBJECT_RECORD_ATTRIBUTES {
                    attrs = read_attributes(&mut q, ctx).ok();
                } else if a.tc == tc::OBJECT_RECORD_ATTRIBUTES_USERDATA {
                    attr_text = read_user_text(&mut q);
                }
            }
            Ok((geom, attrs, attr_text))
        })();
        let (geom, attrs, attr_text) = match got {
            Ok(g) => g,
            Err(e) => {
                if is_too_big(&e) {
                    return Err(e);
                }
                out.unreadable += 1;
                continue;
            }
        };
        let Some(geom) = geom else { continue };
        let cls = geom.obj.cls().to_string();
        if cls == "unknown" || geom.obj.unread() || !READ_KINDS.contains(&cls.as_str()) {
            let k = if cls == "unknown" {
                "other"
            } else if cls == "brep" {
                "oldBrep"
            } else {
                cls.as_str()
            };
            bump(&mut out.unread, k);
        }
        let mut user_text: Vec<UTextOn> = attr_text.into_iter().map(|t| UTextOn { key: t.key, value: t.value, on: "attributes" }).collect();
        user_text.extend(geom.user_text.iter().map(|t| UTextOn { key: t.key.clone(), value: t.value.clone(), on: "geometry" }));
        out.objects.push(ObjRec { user_text, attrs: attrs.unwrap_or_default(), geom: geom.obj });
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------------- scene

/// `Item.kind`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Mesh,
    Curve,
    Instance,
}

/// One scene item (`Item` of scene.js).
#[derive(Clone, Debug)]
pub struct SceneItem {
    pub kind: ItemKind,
    pub name: String,
    pub id: Option<String>,
    pub layer: i64,
    pub color: Option<String>,
    pub hidden: bool,
    /// meshes: `mesh | cached | ours | mixed`
    pub source: &'static str,
    pub user_text: Vec<UTextOn>,
    pub mesh: Option<TriMesh>,
    pub pts: Vec<P3>,
    pub block: String,
    pub xform: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct SceneLayer {
    pub index: usize,
    pub name: String,
    pub color: String,
    pub visible: bool,
    pub material: i32,
}

#[derive(Clone, Debug)]
pub struct SceneBlock {
    pub id: String,
    pub name: String,
    pub items: Vec<SceneItem>,
}

/// `report` of the scene.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub meshes: u64,
    pub faces: f64,
    pub curves: u64,
    pub instances: u64,
    pub blocks: u64,
    pub hidden: u64,
    pub surfaces: Stats,
    pub skipped: Vec<(String, u64)>,
    pub unreadable: u64,
    pub missing_blocks: u64,
    pub linked_blocks: u64,
    pub mitered: u64,
    pub capped: u64,
    pub user_text: u64,
    pub partial: Option<u64>,
}

/// What `toScene` returns.
#[derive(Clone, Debug)]
pub struct Scene {
    pub units_name: String,
    pub units_metres: f64,
    pub layers: Vec<SceneLayer>,
    pub items: Vec<SceneItem>,
    pub blocks: Vec<(String, SceneBlock)>,
    pub report: Report,
    pub notes: Vec<Note>,
    /// the document's user text
    pub user_text: Vec<UText>,
}

/// `toScene` options.
#[derive(Clone, Copy, Debug)]
pub struct SceneOpts {
    pub mode: Mode,
    pub tol: Option<f64>,
    pub max_triangles: f64,
}

impl Default for SceneOpts {
    fn default() -> Self {
        SceneOpts { mode: Mode::CachedFirst, tol: None, max_triangles: 4_000_000.0 }
    }
}

fn hex(c: &[u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn sum(l: &[(String, u64)]) -> u64 {
    l.iter().map(|(_, n)| *n).sum()
}

fn snake(k: &str) -> String {
    let mut s = String::new();
    for c in k.chars() {
        if c.is_ascii_uppercase() {
            s.push('_');
            s.push(c.to_ascii_lowercase());
        } else {
            s.push(c);
        }
    }
    s
}

const KINDS: &[&str] = &[
    "textDot",
    "text",
    "leader",
    "dimension",
    "hatch",
    "light",
    "detail",
    "curveProxy",
    "curveOnSurface",
    "surfaceProxy",
    "offsetSurface",
    "clippingPlane",
    "pointGrid",
    "morphControl",
    "oldBrep",
    "instanceDefinition",
    "layer",
    "material",
    "other",
];
const SURFACE_KINDS: &[&str] =
    &["nurbsSurface", "planeSurface", "revSurface", "sumSurface", "surfaceProxy", "offsetSurface", "clippingPlane", "extrusion"];

/// `KIND_WORDS(k)`: the words for a kind of object in the report (`ccdm.kind.*`, through the app's language).
pub fn kind_words(k: &str) -> String {
    msg(&format!("ccdm.kind.{}", snake(if KINDS.contains(&k) { k } else { "other" })), &[])
}

/// `SURFACE_WORDS(k)`: the words for a kind of surface (`ccdm.surface.*`).
pub fn surface_words(k: &str) -> String {
    let (cls, why) = match k.split_once(':') {
        Some((c, w)) => (c, Some(w)),
        None => (k, None),
    };
    let w = msg(&format!("ccdm.surface.{}", snake(if SURFACE_KINDS.contains(&cls) { cls } else { "other" })), &[]);
    if why == Some("trims") { msg("ccdm.surface.trims", &[("kind".to_string(), w)]) } else { w }
}

/// A lone surface as a one-face brep (its whole domain, untrimmed).
fn surface_brep(s: &Obj) -> Brep {
    Brep {
        c2: Vec::new(),
        c3: Vec::new(),
        s: vec![Some(s.clone())],
        v: Vec::new(),
        e: Vec::new(),
        t: Vec::new(),
        l: Vec::new(),
        f: vec![crate::dm3_objects::BrepFace { li: Vec::new(), si: 0, rev: false, mesh: None, color: None }],
        bbox: [[0.0; 3]; 2],
    }
}

fn is_curve_cls(c: &str) -> bool {
    matches!(c, "nurbsCurve" | "lineCurve" | "polylineCurve" | "arcCurve" | "polyCurve")
}
fn is_surface_only(c: &str) -> bool {
    matches!(c, "nurbsSurface" | "planeSurface" | "revSurface" | "sumSurface")
}

fn note(key: &str, vars: Vec<(&str, String)>) -> Note {
    (key.to_string(), vars.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// `toScene(model, { mode, tol, maxTriangles })`
pub fn to_scene(model: &Model3dm, opts: SceneOpts) -> Scene {
    let mode = opts.mode;
    let mut stats = new_stats();
    let mut report = Report { skipped: model.unread.clone(), unreadable: model.unreadable, ..Default::default() };
    let mut notes = model.notes.clone();
    let layers: Vec<SceneLayer> = model
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| SceneLayer {
            index: i,
            name: if !l.path.is_empty() {
                l.path.clone()
            } else if !l.name.is_empty() {
                l.name.clone()
            } else {
                (i + 1).to_string()
            },
            color: hex(&l.color),
            visible: l.visible && l.shown_by_parent != Some(false),
            material: l.material,
        })
        .collect();
    let layer_at = |i: i32| -> Option<&SceneLayer> { if i < 0 { None } else { layers.get(i as usize) } };
    let material_color = |i: i32| -> Option<String> {
        let m = if i < 0 { None } else { model.materials.get(i as usize) };
        m.and_then(|m| m.as_ref()).and_then(|m| m.diffuse.as_ref()).map(hex)
    };
    let color_of = |a: &Attrs| -> Option<String> {
        let l = layer_at(a.layer);
        match a.color_source {
            1 => match &a.color {
                Some(c) => Some(hex(c)),
                None => l.map(|l| l.color.clone()),
            },
            2 => material_color(if a.material_source == 1 { a.material } else { l.map_or(-1, |l| l.material) })
                .or_else(|| l.map(|l| l.color.clone())),
            _ => l.map(|l| l.color.clone()),
        }
    };
    // the file's tolerance is a modelling tolerance; for triangles we also stay within a small part of each object's size
    let base_tol = {
        let t = opts.tol.filter(|t| *t != 0.0 && !t.is_nan());
        t.or(Some(model.tolerance).filter(|t| *t != 0.0 && !t.is_nan())).unwrap_or(0.01)
    };
    let tol_for = |bbox: Option<[P3; 2]>| -> f64 {
        let Some(b) = bbox else { return base_tol };
        if !(b[0][0] <= b[1][0] && b[0][1] <= b[1][1] && b[0][2] <= b[1][2]) {
            return base_tol;
        }
        let d = cc_m3d::js::hypot3(b[1][0] - b[0][0], b[1][1] - b[0][1], b[1][2] - b[0][2]);
        if d.is_finite() && d > 0.0 { cc_m3d::js::max(base_tol, d * 1.5e-3) } else { base_tol }
    };

    let mut block_of: HashMap<String, String> = HashMap::new(); // object id → block id
    for b in &model.blocks {
        for id in &b.objects {
            if let Some(bid) = &b.id {
                block_of.insert(id.clone(), bid.clone());
            }
        }
    }
    let mut top: Vec<SceneItem> = Vec::new();
    let mut in_block: HashMap<String, SceneItem> = HashMap::new();
    let mut triangles = 0.0f64;

    for o in &model.objects {
        let (attrs, g, user_text) = (&o.attrs, &o.geom, &o.user_text);
        let layer = if attrs.layer >= 0 && (attrs.layer as usize) < layers.len() {
            i64::from(attrs.layer)
        } else if layers.is_empty() {
            -1
        } else {
            0
        };
        let mut base = SceneItem {
            kind: ItemKind::Mesh,
            name: attrs.name.clone(),
            id: attrs.id.clone(),
            layer,
            color: color_of(attrs),
            hidden: !attrs.visible || attrs.mode == 1,
            source: "",
            user_text: user_text.clone(),
            mesh: None,
            pts: Vec::new(),
            block: String::new(),
            xform: Vec::new(),
        };
        let mut item: Option<SceneItem> = None;
        let cls = g.cls();
        let unread = g.unread();
        if cls == "mesh" && !unread {
            if let Obj::Mesh(m) = g {
                let t = mesh_triangles(m);
                if !t.indices.is_empty() {
                    base.source = "mesh";
                    base.mesh = Some(t);
                    item = Some(base.clone());
                }
            }
        } else if (cls == "brep" || is_surface_only(cls)) && !unread {
            let b_owned;
            let b: &Brep = if let Obj::Brep(b) = g {
                b
            } else {
                b_owned = surface_brep(g);
                &b_owned
            };
            let before_cached = stats.cached;
            let before_ours = sum(&stats.ours);
            let tol = tol_for(rough_box_brep(b));
            let t = tessellate_brep(b, tol, mode, cc_m3d::js::max(1000.0, opts.max_triangles - triangles), &mut stats);
            let cached = stats.cached - before_cached;
            let ours = sum(&stats.ours) - before_ours;
            if !t.indices.is_empty() {
                base.source = if cached != 0 && ours != 0 {
                    "mixed"
                } else if cached != 0 {
                    "cached"
                } else {
                    "ours"
                };
                base.mesh = Some(t);
                item = Some(base.clone());
            }
            if cls == "brep" && b.f.iter().any(|f| !surface_ok(b.s.get(f.si.max(0) as usize).and_then(Option::as_ref)) && f.mesh.is_none())
            {
                report.partial = Some(report.partial.unwrap_or(0) + 1);
            }
        } else if cls == "extrusion" && !unread {
            if let Obj::Extrusion(e) = g {
                let m0 = stats.mitered;
                let t = tessellate_extrusion(e, tol_for(rough_box_extrusion(e)), mode, &mut stats);
                if stats.mitered > m0 {
                    report.mitered += 1;
                }
                if let Some(t) = t {
                    if !t.indices.is_empty() {
                        base.source = if mode != Mode::Ours && e.mesh.is_some() { "cached" } else { "ours" };
                        base.mesh = Some(t);
                        item = Some(base.clone());
                    }
                }
            }
        } else if is_curve_cls(cls) && !unread {
            if curve_ok(Some(g)) {
                let pts = sample_curve(g, base_tol, None).pts;
                if pts.len() >= 2 {
                    base.kind = ItemKind::Curve;
                    base.pts = pts;
                    item = Some(base.clone());
                }
            } else {
                bump(&mut report.skipped, cls);
            }
        } else if let (Obj::InstanceRef { idef, xform }, false) = (g, unread) {
            if xform.iter().all(|x| x.is_finite()) {
                base.kind = ItemKind::Instance;
                base.block = idef.clone();
                base.xform = xform.clone();
                item = Some(base.clone());
            }
        }
        let Some(item) = item else { continue };
        if item.kind == ItemKind::Mesh {
            if let Some(m) = &item.mesh {
                triangles += (m.indices.len() / 3) as f64;
            }
        }
        let bid: Option<String> = if attrs.mode == 3 || attrs.id.as_ref().is_some_and(|i| block_of.contains_key(i)) {
            attrs.id.as_ref().and_then(|i| block_of.get(i)).cloned()
        } else {
            None
        };
        if let Some(_bid) = bid {
            if let Some(id) = &attrs.id {
                in_block.entry(id.clone()).or_insert(item);
            }
        } else if attrs.mode == 3 {
            continue; // block geometry no block lists
        } else {
            top.push(item);
        }
    }

    let mut blocks: Vec<(String, SceneBlock)> = Vec::new();
    for b in &model.blocks {
        let items: Vec<SceneItem> = b.objects.iter().filter_map(|id| in_block.get(id).cloned()).collect();
        if b.linked && items.is_empty() {
            report.linked_blocks += 1;
        }
        let id = b.id.clone().unwrap_or_default();
        let sb = SceneBlock { id: id.clone(), name: b.name.clone(), items };
        match blocks.iter_mut().find(|(k, _)| *k == id) {
            Some(slot) => slot.1 = sb,
            None => blocks.push((id, sb)),
        }
    }
    // counts (top level and blocks once each)
    let block_ids: HashSet<String> = blocks.iter().map(|(k, _)| k.clone()).collect();
    let mut count = |it: &SceneItem, report: &mut Report| {
        if it.kind == ItemKind::Mesh {
            report.meshes += 1;
            report.faces += it.mesh.as_ref().map_or(0.0, |m| (m.indices.len() / 3) as f64);
        }
        if it.kind == ItemKind::Curve {
            report.curves += 1;
        }
        if it.kind == ItemKind::Instance {
            report.instances += 1;
            if !block_ids.contains(&it.block) {
                report.missing_blocks += 1;
            }
        }
        if it.hidden {
            report.hidden += 1;
        }
        if !it.user_text.is_empty() {
            report.user_text += 1;
        }
    };
    for it in &top {
        count(it, &mut report);
    }
    for (_, b) in &blocks {
        for it in &b.items {
            count(it, &mut report);
        }
    }
    report.blocks = blocks.iter().filter(|(_, b)| !b.items.is_empty()).count() as u64;
    report.capped = stats.capped;

    // what was not read, in words
    let sk = &report.skipped;
    let get = |k: &str| sk.iter().find(|(c, _)| c == k).map_or(0, |(_, n)| *n);
    let pts = get("point") + get("pointCloud");
    if pts != 0 {
        notes.push(note("ccdm.note.points", vec![("n", pts.to_string())]));
    }
    if get("subd") != 0 {
        notes.push(note("ccdm.note.subd", vec![("n", get("subd").to_string())]));
    }
    let other: Vec<&(String, u64)> = sk.iter().filter(|(k, n)| *n != 0 && !["point", "pointCloud", "subd"].contains(&k.as_str())).collect();
    if !other.is_empty() {
        let n: u64 = other.iter().map(|(_, n)| *n).sum();
        let kinds = other.iter().map(|(k, n)| format!("{} × {}", n, kind_words(k))).collect::<Vec<_>>().join(", ");
        notes.push(note("ccdm.note.skipped", vec![("n", n.to_string()), ("kinds", kinds)]));
    }
    if report.unreadable != 0 {
        notes.push(note("ccdm.note.unreadable", vec![("n", report.unreadable.to_string())]));
    }
    let nr: Vec<&(String, u64)> = stats.not_read.iter().filter(|(_, n)| *n != 0).collect();
    if !nr.is_empty() {
        let n: u64 = nr.iter().map(|(_, n)| *n).sum();
        let kinds = nr.iter().map(|(k, n)| format!("{} × {}", n, surface_words(k))).collect::<Vec<_>>().join(", ");
        notes.push(note("ccdm.note.surfaces", vec![("n", n.to_string()), ("kinds", kinds)]));
    }
    if report.mitered != 0 {
        notes.push(note("ccdm.note.mitered", vec![("n", report.mitered.to_string())]));
    }
    if stats.cached != 0 {
        notes.push(note("ccdm.note.render_mesh", vec![("n", stats.cached.to_string())]));
    }
    if report.missing_blocks != 0 {
        notes.push(note("ccdm.note.missing_block", vec![("n", report.missing_blocks.to_string())]));
    }
    if report.linked_blocks != 0 {
        notes.push(note("ccdm.note.linked_block", vec![("n", report.linked_blocks.to_string())]));
    }
    if report.capped != 0 {
        notes.push(note("ccdm.note.capped", vec![("n", report.capped.to_string())]));
    }
    report.surfaces = stats;
    Scene {
        units_name: model.units.name.clone(),
        units_metres: model.units.metres,
        layers,
        items: top,
        blocks,
        report,
        notes,
        user_text: model.user_text.clone(),
    }
}

/// A box around a brep from what is cheap to reach (its vertices, its curves' break points, control points), for the
/// tessellation tolerance only (the box a file stores is not used: some programs write an empty one).
fn rough_box_brep(g: &Brep) -> Option<[P3; 2]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut add = |p: &[f64; 3]| {
        if p.iter().all(|x| x.is_finite()) {
            for k in 0..3 {
                lo[k] = cc_m3d::js::min(lo[k], p[k]);
                hi[k] = cc_m3d::js::max(hi[k], p[k]);
            }
        }
    };
    for v in &g.v {
        add(v);
    }
    for c in g.c3.iter().flatten() {
        if curve_ok(Some(c)) {
            for p in sample_curve(c, f64::INFINITY, None).pts {
                add(&p);
            }
        }
    }
    for s in g.s.iter().flatten() {
        match s {
            Obj::NurbsSurface(n) => {
                let w = n.dim + usize::from(n.rat);
                let at = |i: usize| n.cvs.get(i).copied().unwrap_or(f64::NAN);
                let mut i = 0;
                while i < n.cvs.len() {
                    if n.rat {
                        let wv = at(i + n.dim);
                        add(&[at(i) / wv, at(i + 1) / wv, at(i + 2) / wv]);
                    } else {
                        add(&[at(i), at(i + 1), if n.dim > 2 { at(i + 2) } else { 0.0 }]);
                    }
                    i += w;
                }
            }
            Obj::RevSurface(r) if curve_ok(r.curve.as_deref()) => {
                let Some(curve) = r.curve.as_deref() else { continue };
                let pts = sample_curve(curve, f64::INFINITY, None).pts;
                let (o, e) = (r.axis[0], r.axis[1]);
                let d = [e[0] - o[0], e[1] - o[1], e[2] - o[2]];
                let hl = cc_m3d::js::hypot3(d[0], d[1], d[2]);
                let l = if hl == 0.0 || hl.is_nan() { 1.0 } else { hl };
                let z = [d[0] / l, d[1] / l, d[2] / l];
                for p in pts {
                    let v = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
                    let t = v[0] * z[0] + v[1] * z[1] + v[2] * z[2];
                    let rr = cc_m3d::js::hypot3(v[0] - t * z[0], v[1] - t * z[1], v[2] - t * z[2]);
                    add(&[o[0] + t * z[0] - rr, o[1] + t * z[1] - rr, o[2] + t * z[2] - rr]);
                    add(&[o[0] + t * z[0] + rr, o[1] + t * z[1] + rr, o[2] + t * z[2] + rr]);
                }
            }
            _ => {}
        }
    }
    if lo[0] <= hi[0] { Some([lo, hi]) } else { None }
}

fn rough_box_extrusion(g: &crate::dm3_objects::Extrusion) -> Option<[P3; 2]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut add = |p: &[f64; 3]| {
        if p.iter().all(|x| x.is_finite()) {
            for k in 0..3 {
                lo[k] = cc_m3d::js::min(lo[k], p[k]);
                hi[k] = cc_m3d::js::max(hi[k], p[k]);
            }
        }
    };
    add(&g.path[0]);
    add(&g.path[1]);
    if let Some(pr) = g.profile.as_deref() {
        if curve_ok(Some(pr)) {
            let pts = sample_curve(pr, f64::INFINITY, None).pts;
            let mut r = 0.0;
            for p in &pts {
                r = cc_m3d::js::max(r, cc_m3d::js::hypot2(p[0], p[1]));
            }
            add(&g.path[0].map(|x| x - r));
            add(&g.path[1].map(|x| x + r));
        }
    }
    if lo[0] <= hi[0] { Some([lo, hi]) } else { None }
}

// ------------------------------------------------------------------------------------------------------- index

const MAGIC: &[u8] = b"3D Geometry File Format ";

/// `is3dm(bytes)`: true when the bytes start like a `.3dm` file.
pub fn is_3dm(bytes: &[u8]) -> bool {
    bytes.len() >= 32 && &bytes[..24] == MAGIC
}

/// `open3dm(bytes, opts)` = `toScene(read3dm(bytes, opts), opts)`.
pub fn open_3dm(bytes: &[u8], limits: Option<Limits>, opts: SceneOpts) -> R<Scene> {
    Ok(to_scene(&read_3dm(bytes, limits)?, opts))
}

impl Scene {
    /// This scene as ModelCraft's importer takes it ([`Scene3dm`]).
    pub fn to_scene3dm(&self) -> Scene3dm {
        let conv = |it: &SceneItem| -> Item3dm {
            let kind = match it.kind {
                ItemKind::Mesh => Kind3dm::Mesh,
                ItemKind::Curve => Kind3dm::Curve,
                ItemKind::Instance => Kind3dm::Instance,
            };
            let mut o = Item3dm::new(kind);
            o.name = Some(it.name.clone());
            o.layer = it.layer;
            o.hidden = it.hidden;
            o.color = it.color.clone();
            o.user_text =
                it.user_text.iter().map(|t| UserText { key: t.key.clone(), value: t.value.clone(), on: Some(t.on.to_string()) }).collect();
            if let Some(m) = &it.mesh {
                o.positions = m.positions.clone();
                o.indices = m.indices.iter().map(|x| f64::from(*x)).collect();
                o.normals = m.normals.clone();
                o.uvs = m.uvs.clone();
                o.colors = m.colors.clone();
                o.tri_face = m.tri_face.as_ref().map(|t| t.iter().map(|x| f64::from(*x)).collect());
            }
            o.pts = it.pts.clone();
            o.block = it.block.clone();
            o.xform = it.xform.clone();
            o
        };
        Scene3dm {
            metres: self.units_metres,
            layers: self.layers.iter().map(|l| Layer3dm { name: l.name.clone(), visible: l.visible }).collect(),
            items: self.items.iter().map(conv).collect(),
            blocks: self
                .blocks
                .iter()
                .map(|(id, b)| (id.clone(), Block3dm { name: b.name.clone(), items: b.items.iter().map(conv).collect() }))
                .collect(),
            cached: self.report.surfaces.cached as f64,
            ours: self.report.surfaces.ours.iter().map(|(_, n)| *n as f64).collect(),
            notes: self.notes.clone(),
        }
    }
}
