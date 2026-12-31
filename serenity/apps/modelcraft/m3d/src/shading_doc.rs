//! shading/doc.js + shading/inside.js (0.7 MT.1/MT.3/MT.6) — the open file's own materials: node graphs by id, saved beside
//! the model. No DOM. Ported from the 0.17.0 `shading/doc.js` and `shading/inside.js`: `ID_RE` (as `is_material_id_form`),
//! `clean_source`, `LIMIT`, `clean_inside`, `needs_body`, `INSIDE_PRESETS` and the `MaterialTable` (create, duplicate,
//! set_inside, find_source, remove, the decals, rename, set_graph, prepare, forget_image, touch_image, image_map, bake, adopt,
//! entry, publish, picture_ids, to_json, load, on_change) and `library_image` (shading/images.js, a library material's
//! texture as a picture).
//!
//! Differences from the page, all forced by the language: `prepare` is synchronous (the resolver returns the picture at
//! once, the page's one `await`); a listener that panics is not caught (the JS catches a throw); the entry published to
//! `materials.rs` carries its colour, roughness, metalness, glass and `pbr` as values (the JS entry computes them on read;
//! the bakes are cached per revision either way) and `layers` bakes on call from a snapshot of the graph and its pictures.
//! The entry's `geo` and `stretch` (shading/geo.js, MW.1585) are not carried: the Rust bake has neither.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::js;
use crate::materials::{self, MaterialEntry, MaterialLayers};
use crate::shading_bake::{Bake, bake_material};
use crate::shading_decal::{LIMIT as DECAL_LIMIT, clean_decal, new_decal_id};
use crate::shading_graph::{clean_graph, new_graph};
use crate::shading_images::{IMG_SIZE, image_keys, resample};
use crate::shading_nodes::Img;
use crate::textures::{TexInput, make_texture};

/// `LIMIT`: at most this many materials in a file.
pub const LIMIT: usize = 512;
/// The bake the colour from afar comes from.
const PREVIEW: usize = 64;
/// `DEPTH` of shading/inside.js.
pub const DEPTH_MIN: f64 = 1e-5;
pub const DEPTH_MAX: f64 = 1e4;
const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn is_hex_color(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b.first() == Some(&b'#') && b.iter().skip(1).all(|c| c.is_ascii_hexdigit())
}
/// `ID_RE` = /^m[a-z0-9]{8}$/: the 'mat:<id>' paint form the kernel accepts.
pub fn is_material_id_form(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 9 && b.first() == Some(&b'm') && b.iter().skip(1).all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}
fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    b.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() })
}
fn finite(x: Option<&Value>) -> Option<f64> {
    x.and_then(|v| v.as_f64()).filter(|v| v.is_finite())
}
fn clampn(x: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    match finite(x) {
        Some(v) => js::max(lo, js::min(hi, v)),
        None => d,
    }
}
fn color_of(x: Option<&Value>, d: &str) -> String {
    match x {
        Some(Value::String(s)) if is_hex_color(s) => s.to_lowercase(),
        _ => d.to_string(),
    }
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `cleanSource(s)`: a material's source from untrusted data (a file): only these fields, as plain text, or None.
pub fn clean_source(s: Option<&Value>) -> Option<Value> {
    let o = s?.as_object()?;
    if o.get("library").and_then(|v| v.as_str()) != Some("librarycraft") {
        return None;
    }
    let uuid = o.get("uuid").and_then(|v| v.as_str()).filter(|u| is_uuid(u))?;
    let version = match o.get("version") {
        Some(Value::Number(n)) => {
            n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9.0e15).map(|f| f.trunc() as i64))
        }
        _ => None,
    }
    .filter(|v| *v >= 1)?;
    let txt = |k: &str, n: usize| o.get(k).and_then(|v| v.as_str()).map(|t| js::slice16(t, n)).unwrap_or_default();
    let url = txt("url", 500);
    let url = if url.starts_with("https://") { url } else { String::new() };
    Some(json!({
        "library": "librarycraft", "uuid": uuid.to_lowercase(), "version": version,
        "license": txt("license", 20), "attribution": txt("attribution", 500), "url": url,
    }))
}

/// `cleanInside(x)`: a fresh inside {tint, tintDepth, fog, fogColor, glow, glowDepth}, or None (untrusted: a file's).
pub fn clean_inside(x: Option<&Value>) -> Option<Value> {
    let o = x?.as_object()?;
    let tint = match o.get("tint") {
        None | Some(Value::Null) => None,
        t => Some(color_of(t, "#ffffff")),
    };
    let tint_depth = clampn(o.get("tintDepth"), DEPTH_MIN, DEPTH_MAX, 0.05);
    let mut fog = clampn(o.get("fog"), 0.0, DEPTH_MAX, 0.0);
    let fog_color = color_of(o.get("fogColor"), "#d0d0d0");
    let glow = clampn(o.get("glow"), 0.0, 1.0, 0.0);
    let glow_depth = clampn(o.get("glowDepth"), DEPTH_MIN, DEPTH_MAX, 0.01);
    if fog > 0.0 && fog < DEPTH_MIN {
        fog = DEPTH_MIN;
    }
    if tint.is_none() && fog <= 0.0 && glow <= 0.0 {
        return None;
    }
    Some(json!({
        "tint": tint, "tintDepth": tint_depth, "fog": fog, "fogColor": fog_color, "glow": glow, "glowDepth": glow_depth,
    }))
}

/// `needsBody(inside)`: light passes through (a tint, or a fog).
pub fn needs_body(inside: Option<&Value>) -> bool {
    let Some(o) = inside.and_then(|v| v.as_object()) else { return false };
    !matches!(o.get("tint"), None | Some(Value::Null)) || o.get("fog").and_then(|v| v.as_f64()).is_some_and(|f| f > 0.0)
}

/// `INSIDE_PRESETS`: [{id, values (material output inputs), inside}], in the JS order.
pub fn inside_presets() -> Vec<Value> {
    let p = |id: &str, color: &str, rough: f64, ior: f64, inside: Value| {
        json!({ "id": id, "values": { "base_color": color, "specular_roughness": rough, "specular_ior": ior },
                "inside": clean_inside(Some(&inside)) })
    };
    vec![
        p("tinted-glass", "#ffffff", 0.02, 1.5, json!({ "tint": "#58a98c", "tintDepth": 0.05 })),
        p("water", "#ffffff", 0.01, 1.33, json!({ "tint": "#b4e0ee", "tintDepth": 0.5 })),
        p("smoke", "#ffffff", 0.0, 1.0, json!({ "tint": "#ffffff", "tintDepth": 1, "fog": 0.06, "fogColor": "#8c8c8c" })),
        p("wax", "#efe0bd", 0.45, 1.45, json!({ "glow": 0.8, "glowDepth": 0.012 })),
        p("leaf", "#4f7d2b", 0.55, 1.4, json!({ "glow": 0.65, "glowDepth": 0.004 })),
        p("jade", "#3f8f68", 0.12, 1.6, json!({ "glow": 0.5, "glowDepth": 0.02 })),
    ]
}

thread_local! {
    static LIB_IMAGES: RefCell<HashMap<String, Option<Img>>> = RefCell::new(HashMap::new());
}

/// `libraryImage(id, which)`: a library material's texture as a picture ('albedo' = its colours, anything else = height in red,
/// roughness in green), or None for a material without a texture. Cached, as the JS does.
pub fn library_image(id: &str, which: &str) -> Option<Img> {
    let key = format!("{id}:{which}");
    if let Some(have) = LIB_IMAGES.with(|c| c.borrow().get(&key).cloned()) {
        return have;
    }
    let mut im = None;
    if let Some(spec) = materials::material(id).and_then(|m| m.tex) {
        if let Ok(t) = make_texture(&TexInput::from_lib(&spec), IMG_SIZE) {
            let n = t.w.saturating_mul(t.h);
            let mut d = vec![0u8; n.saturating_mul(4)];
            for (i, px) in d.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                if which == "albedo" {
                    let (Some(r), Some(g), Some(b)) = (t.albedo.get(i * 4), t.albedo.get(i * 4 + 1), t.albedo.get(i * 4 + 2)) else {
                        continue;
                    };
                    *px = [*r, *g, *b, 255];
                } else {
                    let h = t.height.get(i).copied().unwrap_or(0.0) as f64;
                    let r = t.rough.get(i).copied().unwrap_or(0.0) as f64;
                    *px = [js::round(h * 255.0) as u8, js::round(r * 255.0) as u8, 0, 255];
                }
            }
            im = Some(resample(&Img { w: t.w, h: t.h, data: d }, false));
        }
    }
    LIB_IMAGES.with(|c| c.borrow_mut().insert(key, im.clone()));
    im
}

/// One material of the table: `{id, graph, rev, source?, inside?}`.
#[derive(Clone, Debug)]
pub struct Mat {
    pub id: String,
    pub graph: Value,
    pub rev: i64,
    pub source: Option<Value>,
    pub inside: Option<Value>,
}

type Resolver = Box<dyn Fn(&str) -> Option<Img>>;
type Listener = Box<dyn Fn(Option<&str>)>;

/// `MaterialTable`: the open file's own materials (insertion order kept, as the JS `Map`).
pub struct MaterialTable {
    mats: Vec<Mat>,
    images: HashMap<String, Option<Img>>,
    bakes: HashMap<String, (i64, Rc<Bake>)>,
    resolve_image: Option<Resolver>,
    listeners: Vec<(usize, Listener)>,
    next_listener: usize,
    decals: Vec<Value>,
    rng: Box<dyn FnMut() -> f64>,
}

impl MaterialTable {
    /// `new MaterialTable({resolveImage})` with `rng` standing for `Math.random`.
    pub fn new(resolve_image: Option<Resolver>, rng: Box<dyn FnMut() -> f64>) -> Self {
        MaterialTable {
            mats: Vec::new(),
            images: HashMap::new(),
            bakes: HashMap::new(),
            resolve_image,
            listeners: Vec::new(),
            next_listener: 1,
            decals: Vec::new(),
            rng,
        }
    }
    pub fn size(&self) -> usize {
        self.mats.len()
    }
    pub fn has(&self, id: &str) -> bool {
        self.mats.iter().any(|m| m.id == id)
    }
    pub fn get(&self, id: &str) -> Option<&Mat> {
        self.mats.iter().find(|m| m.id == id)
    }
    fn get_mut(&mut self, id: &str) -> Option<&mut Mat> {
        self.mats.iter_mut().find(|m| m.id == id)
    }
    pub fn list(&self) -> &[Mat] {
        &self.mats
    }
    /// `onChange(fn)`: called after every change (id, or None for several); returns the token for `off_change`.
    pub fn on_change(&mut self, f: Listener) -> usize {
        let t = self.next_listener;
        self.next_listener = self.next_listener.saturating_add(1);
        self.listeners.push((t, f));
        t
    }
    pub fn off_change(&mut self, token: usize) {
        self.listeners.retain(|(k, _)| *k != token);
    }
    fn changed(&self, id: Option<&str>) {
        for (_, f) in &self.listeners {
            f(id);
        }
    }

    /// `newId()`: 'm' and 8 base-36 digits, retried while the file or the library has it.
    pub fn new_id(&mut self) -> String {
        loop {
            let mut s = String::from("m");
            for _ in 0..8 {
                let idx = ((self.rng)() * 36.0).floor() as i64;
                s.push(ALPHABET.get(idx.rem_euclid(36) as usize).map(|c| *c as char).unwrap_or('0'));
            }
            if !self.has(&s) && materials::material(&s).is_none() {
                return s;
            }
        }
    }
    /// `create(name, graph?, source?)` → id.
    pub fn create(&mut self, name: &str, graph: Option<&Value>, source: Option<&Value>) -> String {
        let id = self.new_id();
        let mut g = match graph {
            Some(_) => clean_graph(graph).graph,
            None => new_graph(name),
        };
        if !name.is_empty() {
            if let Some(o) = g.as_object_mut() {
                o.insert("name".into(), json!(js::slice16(name, 80)));
            }
        }
        self.mats.push(Mat { id: id.clone(), graph: g, rev: 1, source: clean_source(source), inside: None });
        self.publish();
        self.changed(Some(&id));
        id
    }
    /// `duplicate(id)` → the copy's id.
    pub fn duplicate(&mut self, id: &str) -> Option<String> {
        let m = self.get(id)?.clone();
        let name = m.graph.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let copy = self.create(&name, Some(&m.graph), m.source.as_ref());
        if m.inside.is_some() {
            self.set_inside(&copy, m.inside.as_ref());
        }
        Some(copy)
    }
    /// `setInside(id, inside)`: what the material is like inside its body, or None for none.
    pub fn set_inside(&mut self, id: &str, inside: Option<&Value>) {
        let c = clean_inside(inside);
        let Some(m) = self.get_mut(id) else { return };
        m.inside = c;
        m.rev += 1;
        self.drop_bakes(id);
        self.publish();
        self.changed(Some(id));
    }
    /// `findSource(uuid, version)` → id.
    pub fn find_source(&self, uuid: &str, version: i64) -> Option<String> {
        self.mats
            .iter()
            .find(|m| {
                m.source.as_ref().is_some_and(|s| {
                    s.get("uuid").and_then(|v| v.as_str()) == Some(uuid) && s.get("version").and_then(|v| v.as_i64()) == Some(version)
                })
            })
            .map(|m| m.id.clone())
    }
    /// `remove(id)`: the material and the decals that wear it.
    pub fn remove(&mut self, id: &str) {
        let Some(pos) = self.mats.iter().position(|m| m.id == id) else { return };
        self.mats.remove(pos);
        self.decals.retain(|d| d.get("material").and_then(|v| v.as_str()) != Some(id));
        self.drop_bakes(id);
        self.publish();
        self.changed(Some(id));
    }
    // ---- decals (MT.6) ----
    fn has_decal(&self, id: &str) -> bool {
        self.decals.iter().any(|d| d.get("id").and_then(|v| v.as_str()) == Some(id))
    }
    /// `addDecal(d)` → id (None at the limit or for a decal that does not clean).
    pub fn add_decal(&mut self, d: &Value) -> Option<String> {
        if i64::try_from(self.decals.len()).unwrap_or(i64::MAX) >= DECAL_LIMIT {
            return None;
        }
        let mut o = d.as_object().cloned().unwrap_or_default();
        let keep = match o.get("id") {
            Some(Value::String(s)) => !s.is_empty() && !self.has_decal(s),
            other => truthy(other),
        };
        if !keep {
            let taken: Vec<String> = self.decals.iter().filter_map(|x| x.get("id").and_then(|v| v.as_str()).map(String::from)).collect();
            let id = new_decal_id(&mut *self.rng, &|x: &str| taken.iter().any(|t| t == x));
            o.insert("id".into(), json!(id));
        }
        let c = clean_decal(Some(&Value::Object(o)))?;
        let mat = c.get("material").and_then(|v| v.as_str())?.to_string();
        if !self.has(&mat) {
            return None;
        }
        let id = c.get("id").and_then(|v| v.as_str())?.to_string();
        match self.decals.iter().position(|x| x.get("id").and_then(|v| v.as_str()) == Some(&id)) {
            Some(p) => {
                if let Some(slot) = self.decals.get_mut(p) {
                    *slot = c;
                }
            }
            None => self.decals.push(c),
        }
        self.publish();
        self.changed(None);
        Some(id)
    }
    /// `updateDecal(id, d)`.
    pub fn update_decal(&mut self, id: &str, d: &Value) -> bool {
        let Some(p) = self.decals.iter().position(|x| x.get("id").and_then(|v| v.as_str()) == Some(id)) else { return false };
        let mut o = self.decals.get(p).and_then(|v| v.as_object()).cloned().unwrap_or_default();
        for (k, v) in d.as_object().cloned().unwrap_or_default() {
            o.insert(k, v);
        }
        o.insert("id".into(), json!(id));
        let Some(c) = clean_decal(Some(&Value::Object(o))) else { return false };
        let ok = c.get("material").and_then(|v| v.as_str()).is_some_and(|m| self.has(m));
        if !ok {
            return false;
        }
        if let Some(slot) = self.decals.get_mut(p) {
            *slot = c;
        }
        self.publish();
        self.changed(None);
        true
    }
    pub fn remove_decal(&mut self, id: &str) {
        if let Some(p) = self.decals.iter().position(|x| x.get("id").and_then(|v| v.as_str()) == Some(id)) {
            self.decals.remove(p);
            self.publish();
            self.changed(None);
        }
    }
    pub fn decal(&self, id: &str) -> Option<&Value> {
        self.decals.iter().find(|x| x.get("id").and_then(|v| v.as_str()) == Some(id))
    }
    pub fn decal_list(&self) -> &[Value] {
        &self.decals
    }
    /// `rename(id, name)`.
    pub fn rename(&mut self, id: &str, name: &str) {
        let n = js::slice16(name, 80);
        let Some(m) = self.get_mut(id) else { return };
        if let Some(o) = m.graph.as_object_mut() {
            o.insert("name".into(), json!(n));
        }
        m.rev += 1;
        self.publish();
        self.changed(Some(id));
    }
    /// `setGraph(id, graph)`: the graph goes through `clean_graph`.
    pub fn set_graph(&mut self, id: &str, graph: &Value) {
        let g = clean_graph(Some(graph)).graph;
        let Some(m) = self.get_mut(id) else { return };
        m.graph = g;
        m.rev += 1;
        self.drop_bakes(id);
        self.publish();
        self.changed(Some(id));
    }
    fn drop_bakes(&mut self, id: &str) {
        let pre = format!("{id}@");
        self.bakes.retain(|k, _| !k.starts_with(&pre));
    }

    /// `prepare(id?)`: loads the pictures a graph (or every graph) reads; returns how many arrived. A graph whose pictures
    /// just arrived gets a new revision.
    pub fn prepare(&mut self, id: Option<&str>) -> usize {
        let mut keys: Vec<String> = Vec::new();
        for m in &self.mats {
            if id.is_some_and(|i| i != m.id) {
                continue;
            }
            for k in image_keys(&m.graph) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        let mut fresh: Vec<String> = Vec::new();
        for k in keys {
            if matches!(self.images.get(&k), Some(Some(_))) {
                continue;
            }
            if let Some(rest) = k.strip_prefix("lib:") {
                let mut it = rest.splitn(2, ':');
                let (mid, which) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
                self.images.insert(k.clone(), library_image(mid, which));
                continue;
            }
            let im = self.resolve_image.as_ref().and_then(|f| f(&k));
            if im.is_some() {
                fresh.push(k.clone());
            }
            self.images.insert(k, im);
        }
        let mut any = false;
        let hit: Vec<String> =
            self.mats.iter().filter(|m| image_keys(&m.graph).iter().any(|k| fresh.contains(k))).map(|m| m.id.clone()).collect();
        for h in &hit {
            if let Some(m) = self.get_mut(h) {
                m.rev += 1;
            }
            self.drop_bakes(h);
            any = true;
        }
        if any {
            self.publish();
            self.changed(None);
        }
        fresh.len()
    }
    fn reading(&self, key: &str) -> Vec<String> {
        self.mats.iter().filter(|m| image_keys(&m.graph).iter().any(|k| k == key)).map(|m| m.id.clone()).collect()
    }
    /// `forgetImage(key)`: a picture changed or went: the graphs that read it bake again.
    pub fn forget_image(&mut self, key: &str) {
        if self.images.remove(key).is_some() {
            for h in self.reading(key) {
                if let Some(m) = self.get_mut(&h) {
                    m.rev += 1;
                }
                self.drop_bakes(&h);
            }
        }
    }
    /// `touchImage(key)`: a picture was changed in place: what reads it bakes again, keeping the picture.
    pub fn touch_image(&mut self, key: &str) -> bool {
        let hit = self.reading(key);
        for h in &hit {
            if let Some(m) = self.get_mut(h) {
                m.rev += 1;
            }
            self.drop_bakes(h);
        }
        if hit.is_empty() {
            return false;
        }
        self.publish();
        self.changed(None);
        true
    }
    /// `imageMap(graph)`: the pictures for a bake: prepared ones, library textures made on the spot.
    pub fn image_map(&mut self, graph: &Value) -> HashMap<String, Img> {
        let mut map = HashMap::new();
        for k in image_keys(graph) {
            if !self.images.contains_key(&k) {
                if let Some(rest) = k.strip_prefix("lib:") {
                    let mut it = rest.splitn(2, ':');
                    let (mid, which) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
                    self.images.insert(k.clone(), library_image(mid, which));
                }
            }
            if let Some(Some(im)) = self.images.get(&k) {
                map.insert(k, im.clone());
            }
        }
        map
    }
    /// `bake(id, size = 512)`: shading/bake.js, kept until the graph changes.
    pub fn bake(&mut self, id: &str, size: usize) -> Result<Option<Rc<Bake>>, &'static str> {
        let Some(m) = self.get(id) else { return Ok(None) };
        let (rev, graph) = (m.rev, m.graph.clone());
        let key = format!("{id}@{size}");
        if let Some((r, b)) = self.bakes.get(&key) {
            if *r == rev {
                return Ok(Some(Rc::clone(b)));
            }
        }
        let imgs = self.image_map(&graph);
        let b = Rc::new(bake_material(&graph, size, Some(&imgs))?);
        self.bakes.insert(key, (rev, Rc::clone(&b)));
        Ok(Some(b))
    }
    /// `adopt(id, size, bake)`: stores one made elsewhere (the GPU).
    pub fn adopt(&mut self, id: &str, size: usize, bake: Bake) {
        if let Some(rev) = self.get(id).map(|m| m.rev) {
            self.bakes.insert(format!("{id}@{size}"), (rev, Rc::new(bake)));
        }
    }

    /// `entry(id)`: the materials.js entry (see the module note on what is a value here).
    pub fn entry(&mut self, id: &str) -> Option<MaterialEntry> {
        let m = self.get(id)?.clone();
        let small = self.bake(id, PREVIEW).ok().flatten()?;
        let big = self.bake(id, IMG_SIZE).ok().flatten()?;
        let body = needs_body(m.inside.as_ref());
        let color = if body {
            let i = m.inside.as_ref();
            let tint = i.and_then(|v| v.get("tint")).and_then(|v| v.as_str()).unwrap_or("");
            let fog = i.and_then(|v| v.get("fog")).and_then(|v| v.as_f64()).unwrap_or(0.0);
            if !tint.is_empty() && tint != "#ffffff" {
                tint.to_string()
            } else if fog > 0.0 {
                i.and_then(|v| v.get("fogColor")).and_then(|v| v.as_str()).unwrap_or("").to_string()
            } else {
                "#dce8ee".to_string()
            }
        } else {
            small.color.clone()
        };
        let glass = if body { js::max(0.6, small.glass) } else { small.glass };
        let snap_graph = m.graph.clone();
        let snap_imgs = self.image_map(&snap_graph);
        let layers = Arc::new(SnapshotBaker { graph: snap_graph, images: snap_imgs });
        let name = m.graph.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        Some(MaterialEntry {
            id: id.to_string(),
            cat: "mine".into(),
            name,
            color,
            rough: small.rough,
            metal: small.metal,
            glass,
            tex: None,
            bump: 0.0,
            ior: None,
            disp: None,
            node: true,
            pbr: Some(Value::Object(big.pbr.clone())),
            mapping: Some(small.mapping as i32),
            size: Some(small.size),
            rev: Some(m.rev),
            layers: Some(Arc::new(move |size| layers.layers(size))),
        })
    }
    /// `publish()`: registers every entry and decal with render/materials.js.
    pub fn publish(&mut self) {
        let ids: Vec<String> = self.mats.iter().map(|m| m.id.clone()).collect();
        let entries: Vec<MaterialEntry> = ids.iter().filter_map(|i| self.entry(i)).collect();
        materials::set_document_materials(&entries);
        materials::set_document_decals(&self.decals);
    }
    /// `pictureIds()`: the model pictures ('img:<id>') any graph reads (the file keeps them).
    pub fn picture_ids(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for m in &self.mats {
            for k in image_keys(&m.graph) {
                if let Some(p) = k.strip_prefix("img:") {
                    if !out.iter().any(|x| x == p) {
                        out.push(p.to_string());
                    }
                }
            }
        }
        out
    }
    /// `toJSON()` → {format: 'cc-materials', version: 1, materials, decals?} | None (no materials).
    pub fn to_json(&self) -> Option<Value> {
        if self.mats.is_empty() {
            return None;
        }
        let mats: Vec<Value> = self
            .mats
            .iter()
            .map(|m| {
                let mut o = Map::new();
                o.insert("id".into(), json!(m.id));
                o.insert("graph".into(), m.graph.clone());
                if let Some(s) = &m.source {
                    o.insert("source".into(), s.clone());
                }
                if let Some(i) = &m.inside {
                    o.insert("inside".into(), i.clone());
                }
                Value::Object(o)
            })
            .collect();
        let mut o = Map::new();
        o.insert("format".into(), json!("cc-materials"));
        o.insert("version".into(), json!(1));
        o.insert("materials".into(), Value::Array(mats));
        if !self.decals.is_empty() {
            o.insert("decals".into(), Value::Array(self.decals.clone()));
        }
        Some(Value::Object(o))
    }
    /// `load(json)` → (count, dropped): untrusted, every graph goes through `clean_graph`, at most `LIMIT` materials.
    pub fn load(&mut self, j: Option<&Value>) -> (usize, i64) {
        self.mats.clear();
        self.bakes.clear();
        self.decals.clear();
        let mut dropped = 0i64;
        let ok = j.and_then(|v| v.as_object()).filter(|o| {
            o.get("format").and_then(|v| v.as_str()) == Some("cc-materials") && o.get("materials").is_some_and(|m| m.is_array())
        });
        match (ok, j) {
            (Some(o), _) => {
                for x in o.get("materials").and_then(|v| v.as_array()).map(|v| v.as_slice()).unwrap_or(&[]) {
                    let id = x.get("id").and_then(|v| v.as_str());
                    let bad = self.mats.len() >= LIMIT
                        || !x.is_object()
                        || id.is_none_or(|s| !is_material_id_form(s))
                        || id.is_some_and(|s| self.has(s));
                    let Some(id) = id.filter(|_| !bad) else {
                        dropped += 1;
                        continue;
                    };
                    let r = clean_graph(x.get("graph"));
                    dropped += i64::from(r.dropped != 0);
                    self.mats.push(Mat {
                        id: id.to_string(),
                        graph: r.graph,
                        rev: 1,
                        source: clean_source(x.get("source")),
                        inside: clean_inside(x.get("inside")),
                    });
                }
                let none: Vec<Value> = Vec::new();
                let decals = o.get("decals").and_then(|v| v.as_array()).unwrap_or(&none);
                for x in decals {
                    let c = if i64::try_from(self.decals.len()).unwrap_or(i64::MAX) < DECAL_LIMIT { clean_decal(Some(x)) } else { None };
                    let Some(c) = c else {
                        dropped += 1;
                        continue;
                    };
                    let did = c.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let mat_ok = c.get("material").and_then(|v| v.as_str()).is_some_and(|m| self.has(m));
                    if self.has_decal(&did) || !mat_ok {
                        dropped += 1;
                        continue;
                    }
                    self.decals.push(c);
                }
            }
            (None, Some(v)) if truthy(Some(v)) => dropped += 1,
            _ => {}
        }
        self.publish();
        self.changed(None);
        (self.mats.len(), dropped)
    }
}

/// The part of an entry that bakes on call: a snapshot of the graph and its pictures.
struct SnapshotBaker {
    graph: Value,
    images: HashMap<String, Img>,
}

impl SnapshotBaker {
    /// `layers(size)`: base/data/emit with the flags; None when the graph carries no layer.
    fn layers(&self, size: usize) -> Option<MaterialLayers> {
        let b = bake_material(&self.graph, size, Some(&self.images)).ok()?;
        if b.base.is_none() && b.data.is_none() && b.emit.is_none() {
            return None;
        }
        Some(MaterialLayers {
            base: b.base.clone(),
            data: b.data.clone(),
            emit: b.emit.clone(),
            size: b.size,
            rough: b.flags_rough,
            normal: b.flags_normal,
            metal: b.flags_metal,
            opacity: b.flags_opacity,
            mapping: b.mapping as i32,
            sharpness: b.sharpness,
            normal_strength: b.normal_strength,
        })
    }
}
