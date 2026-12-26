//! game-set.js (0.14 MW.149) — Game engine set: levels of detail and collision shapes of an object, named for import
//! into a game engine. The pure half: the triangles of a definition as it shows, the plan for a selection (names,
//! shared copies, the set it already has), and the work (reduced levels, collision shapes). `makeSet`, which writes the
//! meshes into the model, is not here. A mesh definition is read from its base mesh (its modifier stack has no
//! counterpart in this crate).

use std::collections::{HashMap, HashSet};

use crate::def::{Def, face_tris};
use crate::game_set_names::{is_part_of, name_of_placement, set_members};
use crate::hull::{box_tris, hull_tris};
use crate::js;
use crate::mesh_reduce::{ReduceInput, reduce};
use crate::model::Model;
use crate::model_extra::is_stacked;
use crate::ops::Sel;
use crate::paint::{image_uv, is_image_paint};
use crate::vec::{M4, apply, det3, ident, invert, mmul};

pub const MAX_PIECES: usize = 32;
pub const MAX_LEVELS: usize = 4;

/// `cleanBase(raw)`: letters, digits and _ only (by UTF-16 unit, at most 100), else "Object".
pub fn clean_base(raw: &str) -> String {
    let units: Vec<u16> =
        raw.encode_utf16().map(|u| if u < 128 && ((u as u8).is_ascii_alphanumeric() || u == 95) { u } else { 95 }).take(100).collect();
    let s = String::from_utf16_lossy(&units);
    if s.bytes().any(|b| b.is_ascii_alphanumeric()) { s } else { "Object".to_string() }
}

/// The triangles of a definition and what it holds, as it shows, in its own coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tris {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub paints: Option<Vec<Option<String>>>,
    pub uvs: Option<Vec<f64>>,
}

fn key_of(p: [f64; 3]) -> [u64; 3] {
    // `Math.round(x * 1e7)`, with -0 and 0 the same key
    let k = |x: f64| (js::round(x * 1e7) + 0.0).to_bits();
    [k(p[0]), k(p[1]), k(p[2])]
}

struct Collector {
    t: Tris,
    key: HashMap<[u64; 3], u32>,
    paints: Vec<Option<String>>,
    uvs: Vec<f64>,
    any_uv: bool,
    any_paint: bool,
}

impl Collector {
    fn vid(&mut self, p: [f64; 3]) -> u32 {
        let k = key_of(p);
        if let Some(i) = self.key.get(&k) {
            return *i;
        }
        let i = (self.t.positions.len() / 3) as u32;
        self.key.insert(k, i);
        self.t.positions.extend_from_slice(&p);
        i
    }
    fn add(&mut self, pts: [[f64; 3]; 3], paint: Option<&str>, uv: Option<[[f64; 2]; 3]>, mirror: bool) {
        let order = if mirror { [0, 2, 1] } else { [0, 1, 2] };
        let v = [self.vid(pts[order[0]]), self.vid(pts[order[1]]), self.vid(pts[order[2]])];
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            return;
        }
        self.t.indices.extend_from_slice(&v);
        let paint = paint.filter(|p| !p.is_empty());
        self.paints.push(paint.map(str::to_string));
        if paint.is_some() {
            self.any_paint = true;
        }
        if uv.is_some() {
            self.any_uv = true;
        }
        for k in order {
            match uv {
                Some(u) => self.uvs.extend_from_slice(&u[k]),
                None => self.uvs.extend_from_slice(&[0.0, 0.0]),
            }
        }
    }
}

fn paint_uv(paint: &str, p: [f64; 3]) -> [f64; 2] {
    image_uv(paint, p).unwrap_or([f64::NAN, f64::NAN])
}

fn visit(model: &Model, c: &mut Collector, d: &Def, m: &M4, color: Option<&str>, depth: u32, off: &HashSet<String>) {
    if depth > 32 {
        return;
    }
    let mirror = det3(m) < 0.0;
    if let Some(mesh) = &d.mesh {
        let uvs = mesh.attr_array("uv");
        let t = mesh.triangulate(false);
        for i in 0..t.n {
            let paint = mesh.face_paint(t.face[i]).or_else(|| color.map(str::to_string)).filter(|p| !p.is_empty());
            let hs = [t.tri[i * 3], t.tri[i * 3 + 1], t.tri[i * 3 + 2]];
            let local = hs.map(|h| mesh.pos(mesh.half_edge_vertex(h)));
            let uv = match (uvs, &paint) {
                (Some(a), _) => Some(hs.map(|h| [a[h as usize * 2], a[h as usize * 2 + 1]])),
                (None, Some(p)) if is_image_paint(p) => Some(local.map(|q| paint_uv(p, q))),
                _ => None,
            };
            c.add(local.map(|q| apply(m, q)), paint.as_deref(), uv, mirror);
        }
    } else {
        for f in d.faces.values() {
            if f.hidden {
                continue;
            }
            let paint = f.color.as_deref().filter(|p| !p.is_empty()).or(color);
            for tri in face_tris(d, f) {
                let mut local = [[0.0; 3]; 3];
                for (k, v) in tri.iter().enumerate() {
                    local[k] = d.verts.get(*v).copied().unwrap_or([f64::NAN; 3]);
                }
                let uv = paint.filter(|p| is_image_paint(p)).map(|p| local.map(|q| paint_uv(p, q)));
                c.add(local.map(|q| apply(m, q)), paint, uv, mirror);
            }
        }
    }
    for sub in d.insts.values() {
        if sub.hidden || sub.tag.as_deref().is_some_and(|t| !t.is_empty() && off.contains(t)) {
            continue;
        }
        let col = sub.color.as_deref().filter(|p| !p.is_empty()).or(color);
        if let Some(sd) = model.defs.get(&sub.def) {
            visit(model, c, sd, &mmul(m, &sub.m), col, depth + 1, off);
        }
    }
}

/// `collect(model, def)`.
pub fn collect(model: &Model, def: &Def) -> Tris {
    let mut c = Collector { t: Tris::default(), key: HashMap::new(), paints: Vec::new(), uvs: Vec::new(), any_uv: false, any_paint: false };
    let off = model.hidden_tags();
    visit(model, &mut c, def, &ident(), None, 0, &off);
    let mut t = std::mem::take(&mut c.t);
    t.paints = if c.any_paint { Some(c.paints) } else { None };
    t.uvs = if c.any_uv { Some(c.uvs) } else { None };
    t
}

/// What the plan holds for one selected object.
#[derive(Clone, Debug)]
pub struct PlanItem {
    pub iid: f64,
    pub base: String,
    pub renamed: bool,
    pub shown: String,
    pub shared: f64,
    pub old: Vec<f64>,
    pub tris: Tris,
    pub linear: M4,
}

/// `planSet(model, path, sel)`: the items, or the refusal code ('none' | 'loose' | 'stacked' | 'member' | 'empty') and the name.
pub fn plan_set(model: &Model, path: &[f64], sel: &[Sel]) -> Result<Vec<PlanItem>, (&'static str, Option<String>)> {
    if sel.is_empty() {
        return Err(("none", None));
    }
    if sel.iter().any(|s| s.t != "i") {
        return Err(("loose", None));
    }
    let ctx = model.context(path).ok_or(("none", None))?;
    let cdef = model.defs.get(&ctx.def).ok_or(("none", None))?;
    if is_stacked(cdef) {
        return Err(("stacked", None));
    }
    let mut ids: Vec<f64> = Vec::new();
    for s in sel {
        if !ids.iter().any(|x| x.to_bits() == s.id.to_bits() || *x == s.id) && cdef.insts.has(s.id) {
            ids.push(s.id);
        }
    }
    if ids.is_empty() {
        return Err(("none", None));
    }
    let members = set_members(model, cdef);
    let counts = model.instance_counts();
    let mut claimed: Vec<String> = Vec::new();
    let mut items = Vec::new();
    for iid in ids {
        let Some(inst) = cdef.insts.get(iid) else { continue };
        let shown = name_of_placement(model, inst);
        if members.contains(&iid) {
            return Err(("member", Some(shown)));
        }
        let Some(def) = model.defs.get(&inst.def) else { continue };
        let tris = collect(model, def);
        if tris.indices.is_empty() {
            return Err(("empty", Some(shown)));
        }
        let is_set = shown.encode_utf16().count() > 5 && shown.ends_with("_LOD0");
        let raw: String = if is_set { shown[..shown.len() - 5].to_string() } else { shown.clone() };
        // the set it already has, found by the names (not when another object beside it carries the same name)
        let twin = cdef.insts.iter().any(|(id, i)| id != iid && name_of_placement(model, i) == shown);
        let old: Vec<f64> = if is_set && !twin {
            cdef.insts
                .iter()
                .filter(|(id, i)| *id != iid && members.contains(id) && is_part_of(&name_of_placement(model, i), &raw))
                .map(|(id, _)| id)
                .collect()
        } else {
            Vec::new()
        };
        // a name another set holds anywhere in the model is not taken again
        let mut others: Vec<String> = claimed.clone();
        for d in model.defs.values() {
            for (id, i) in d.insts.iter() {
                if !(d.id == ctx.def && (id == iid || old.contains(&id))) {
                    others.push(name_of_placement(model, i));
                }
            }
        }
        let clean = clean_base(&raw);
        let mut base = clean.clone();
        let mut k = 2;
        while others.iter().any(|n| *n == format!("{base}_LOD0") || is_part_of(n, &base)) {
            base = format!("{clean}_{k}");
            k += 1;
        }
        claimed.push(format!("{base}_LOD0"));
        // the linear part of where the object stands: sizes as in the model, the origin left at the object's own
        let w = mmul(&ctx.m, &inst.m);
        let mut linear: M4 = [w[0], w[1], w[2], 0.0, w[4], w[5], w[6], 0.0, w[8], w[9], w[10], 0.0, 0.0, 0.0, 0.0, 1.0];
        if !(det3(&linear).abs() > 1e-12) {
            linear = ident();
        }
        let shared = counts.get(&inst.def).copied().filter(|n| js::truthy(*n)).unwrap_or(1.0);
        items.push(PlanItem { iid, renamed: base != raw, base, shown, shared, old, tris, linear });
    }
    Ok(items)
}

fn moved(positions: &[f64], m: &M4) -> Vec<f64> {
    let mut out = vec![0.0; positions.len()];
    for i in (0..positions.len() / 3).map(|i| i * 3) {
        let p = apply(m, [positions[i], positions[i + 1], positions[i + 2]]);
        out[i..i + 3].copy_from_slice(&p);
    }
    out
}

/// `loosePieces(tris)`: the points of each loose piece (triangles joined by shared corners), largest first.
pub fn loose_pieces(positions: &[f64], indices: &[u32]) -> Vec<Vec<f64>> {
    let n = positions.len() / 3;
    let mut up: Vec<usize> = (0..n).collect();
    fn find(up: &mut [usize], mut a: usize) -> usize {
        while up[a] != a {
            up[a] = up[up[a]];
            a = up[a];
        }
        a
    }
    for t in indices.as_chunks::<3>().0.iter() {
        for k in 1..3 {
            let (a, b) = (find(&mut up, t[0] as usize), find(&mut up, t[k] as usize));
            if a != b {
                up[b] = a;
            }
        }
    }
    let mut pieces: Vec<Vec<f64>> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    let mut seen = vec![false; n];
    for &v in indices {
        let v = v as usize;
        if v >= n || seen[v] {
            continue;
        }
        seen[v] = true;
        let r = find(&mut up, v);
        let i = *at.entry(r).or_insert_with(|| {
            pieces.push(Vec::new());
            pieces.len() - 1
        });
        pieces[i].extend_from_slice(&positions[v * 3..v * 3 + 3]);
    }
    pieces.sort_by_key(|p| std::cmp::Reverse(p.len()));
    pieces
}

/// One reduced level of detail.
#[derive(Clone, Debug)]
pub struct Level {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub paints: Option<Vec<String>>,
    pub uvs: Option<Vec<f64>>,
    pub before: usize,
    pub after: usize,
    pub deviation: f64,
}

/// A planned object with its levels and collision shapes.
#[derive(Clone, Debug)]
pub struct Worked {
    pub item: PlanItem,
    pub levels: Vec<Level>,
    pub shapes: Vec<Vec<[[f64; 3]; 3]>>,
}

/// `workOut(plan, {shares, collision})` refusals: 'small' | 'flat' | 'pieces', the object's name and the count.
pub type WorkError = (&'static str, String, f64);

/// `workOut(plan, {shares, collision})`; `collision` = 'none' | 'box' | 'hull' | 'pieces'.
pub fn work_out(plan: &[PlanItem], shares: &[f64], collision: &str) -> Result<Vec<Worked>, WorkError> {
    let mut items = Vec::new();
    for it in plan {
        let mut levels = Vec::new();
        if !shares.is_empty() {
            let scaled = moved(&it.tris.positions, &it.linear);
            let back = invert(&it.linear);
            let paints: Option<Vec<String>> = it.tris.paints.as_ref().map(|p| p.iter().map(|x| x.clone().unwrap_or_default()).collect());
            for share in shares.iter().take(MAX_LEVELS) {
                let input =
                    ReduceInput { positions: &scaled, indices: &it.tris.indices, paints: paints.as_deref(), uvs: it.tris.uvs.as_deref() };
                let Ok(r) = reduce(&input, Some(*share), None, true) else {
                    return Err(("small", it.shown.clone(), it.tris.indices.len() as f64 / 3.0));
                };
                levels.push(Level {
                    positions: moved(&r.positions, &back),
                    indices: r.indices,
                    paints: r.paints,
                    uvs: r.uvs,
                    before: r.before,
                    after: r.after,
                    deviation: r.deviation,
                });
            }
        }
        let mut shapes = Vec::new();
        if collision != "none" {
            let mut clouds = vec![it.tris.positions.clone()];
            if collision == "pieces" {
                clouds = loose_pieces(&it.tris.positions, &it.tris.indices);
                if clouds.len() > MAX_PIECES {
                    return Err(("pieces", it.shown.clone(), clouds.len() as f64));
                }
            }
            for cloud in &clouds {
                let r = if collision == "box" { box_tris(cloud, 0.0) } else { hull_tris(cloud, None) };
                if !r.ok || !(r.stats.volume > 0.0) {
                    return Err(("flat", it.shown.clone(), f64::NAN));
                }
                shapes.push(r.tris);
            }
        }
        items.push(Worked { item: it.clone(), levels, shapes });
    }
    Ok(items)
}
