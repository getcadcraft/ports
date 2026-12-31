//! shapes-shelf-resize.js (0.17.0; 0.16 MW.1265, MW.1438, MW.1691), the functions that stand on the model: a placed studded brick
//! whose mesh is still the one its recipe made is made again when it is scaled or a size is typed ([`whole_shape`], [`remake`],
//! [`whole_scale`], [`whole_type`]), a group scaled as a whole makes the bricks under it again ([`holders`], [`group_scope`],
//! [`bricks_under`], [`group_scale`]), and one fit is given to every brick of the design ([`stud_bricks`], [`as_made`],
//! [`fit_all`]). The standalone helpers (`unscaled`, `boxThrough`, `linearSame`, `workedOut`, the paint carriers) are in
//! [`crate::shelf_resize`].
//!
//! What the JS reaches for and this file supplies: `wholeSizes` / `makeShape` for the four stud recipes ([`whole_sizes`],
//! [`make_shape`]), `shapeMesh` with the sharp edges of a solid marked `sharp` ([`shape_to_mesh`]), `model.lockOf` ([`lock_of`]),
//! a `model.bbox` that reads a mesh definition ([`mesh_bbox`]) and `makeUnique` for a mesh definition
//! ([`crate::model::Model::make_unique`] has the mesh branch).
//!
//! The Rust model has no modifier stack, curve object or drawing record on a mesh definition (`d.mods?.length`, `d.curve`):
//! they read as absent, which is what a definition without them reads as in the JS.

use std::collections::{HashMap, HashSet};

use crate::def::ShapeRec;
use crate::js;
use crate::mesh_ws::{FL_SHARP, Mesh};
use crate::model::Model;
use crate::model_extra::is_stacked;
use crate::ops::{Sel, transform_sel};
use crate::shapeshelf::Shape;
use crate::shelf_place::mesh_sig;
use crate::shelf_resize::{
    StudSizes as WholeLineSizes, WholeResult, WorkedFlags, box_through, carry_paint, linear_same, same_paint, unscaled, worked_out,
};
use crate::shelf_stud::{
    STUD_IDS, StudSizes, stud_brick, stud_clamp_sizes, stud_default_sizes, stud_holes, stud_keys, stud_under, stud_whole_scaled,
    stud_whole_step, studs_only,
};
use crate::vec::{BBox, M4, P3, apply, bbox_add, invert, mmul, translation};

/// `wholeSizes(id)`: the sizes of recipe `id` that are whole counts, in recipe order (`None` for a recipe without any).
pub fn whole_sizes(id: &str) -> Option<&'static [&'static str]> {
    match id {
        "studBrick" => Some(&["nx", "ny", "plates"]),
        "studHoles" | "studUnder" | "studsOnly" => Some(&["nx", "ny"]),
        _ => None,
    }
}

/// `pieceSizes(p)`: the brick's defaults with `hollow` 0, the given sizes over them.
fn piece_sizes(p: &HashMap<String, f64>) -> StudSizes {
    let mut all = stud_default_sizes("studBrick").unwrap_or_default();
    all.insert("hollow".to_string(), 0.0);
    for (k, v) in p {
        all.insert(k.clone(), *v);
    }
    StudSizes::from_map(&all)
}

/// `makeShape(id, sizes)` for the stud recipes: `d.make(clampSizes(id, sizes))`.
pub fn make_shape(id: &str, sizes: &HashMap<String, f64>) -> Option<Shape> {
    let c = stud_clamp_sizes(id, sizes)?;
    Some(match id {
        "studBrick" => stud_brick(&StudSizes::from_map(&c)),
        "studHoles" => stud_holes(&piece_sizes(&c)),
        "studUnder" => stud_under(&piece_sizes(&c)),
        _ => studs_only(&piece_sizes(&c)),
    })
}

/// `shapeMesh(solid)` of a stud solid (`sharp: true`): a mesh of the points and faces, the edges between faces more than 30
/// degrees apart marked sharp (`markSharp`). `None` where the mesh refuses the faces.
pub fn shape_to_mesh(solid: &Shape) -> Option<Mesh> {
    let mut m = Mesh::new();
    let p: Vec<f64> = solid.pts.iter().flat_map(|q| q.iter().copied()).collect();
    let fc: Vec<i32> = solid.faces.iter().map(|f| i32::try_from(f.len()).unwrap_or(i32::MAX)).collect();
    let fi: Vec<i32> = solid.faces.iter().flatten().map(|&i| i32::try_from(i).unwrap_or(i32::MAX)).collect();
    m.bulk(&p, solid.pts.len(), &fc, &fi).ok()?;
    let mut n: Vec<P3> = Vec::new();
    for f in 0..m.nf {
        let t = m.face_normal_raw(i32::try_from(f).ok()?);
        let l = js::or(js::hypot3(t[0], t[1], t[2]), 1.0);
        n.push([t[0] / l, t[1] / l, t[2] / l]);
    }
    let lim = (std::f64::consts::PI / 6.0).cos();
    for h in 0..m.nh {
        let h = i32::try_from(h).ok()?;
        let o = m.half_edge_twin(h);
        if o <= h {
            continue;
        }
        let a = n.get(usize::try_from(m.half_edge_face(h)).ok()?)?;
        let b = n.get(usize::try_from(m.half_edge_face(o)).ok()?)?;
        if a[0] * b[0] + a[1] * b[1] + a[2] * b[2] < lim {
            m.set_edge_flag(h, FL_SHARP, true);
        }
    }
    Some(m)
}

/// `meshSig(mesh)`.
pub fn mesh_sig_of(mesh: &Mesh) -> String {
    mesh_sig(mesh.vertex_count(), mesh.face_count(), mesh.bounds().as_ref())
}

/// `model.lockOf(def, iid)`: the locked folder a placement is in (itself or an outer one), if any.
pub fn lock_of(model: &Model, def: &str, iid: f64) -> Option<String> {
    let folder = model.defs.get(def)?.insts.get(iid)?.folder.as_ref()?;
    model.locked_folder(folder).map(|f| f.id.clone())
}

/// `model.bbox(def, m)` where a mesh definition's box is that of its mesh (`d.shown`; no modifier stack here).
pub fn mesh_bbox(model: &Model, def: &str, m: &M4) -> Option<BBox> {
    let mut bb: Option<BBox> = None;
    model.walk(def, m, &mut |d, wm, _, _| {
        if let Some(mesh) = &d.mesh {
            for v in 0..mesh.nv {
                if let Ok(v) = i32::try_from(v)
                    && !mesh.vert_dead(v)
                {
                    bb = Some(bbox_add(bb.take(), apply(wm, mesh.pos(v))));
                }
            }
            return true;
        }
        for p in d.verts.values() {
            bb = Some(bbox_add(bb.take(), apply(wm, *p)));
        }
        true
    });
    bb
}

/// What `wholeShape` finds: the placement `iid` of `parent`, its mesh definition `d` and the recipe's id and sizes.
#[derive(Debug, Clone, PartialEq)]
pub struct Whole {
    pub parent: String,
    pub iid: f64,
    pub d: String,
    pub id: String,
    pub sizes: HashMap<String, f64>,
}

/// The recipe's sizes as a map.
pub fn sizes_of(sh: &ShapeRec) -> HashMap<String, f64> {
    sh.sizes.iter().cloned().collect()
}

/// The sizes in the order the recipe lists them (what `clampSizes` returns), keys the recipe lacks left out.
pub fn ordered(id: &str, sizes: &HashMap<String, f64>) -> Vec<(String, f64)> {
    stud_keys(id).unwrap_or(&[]).iter().filter_map(|k| sizes.get(*k).map(|v| ((*k).to_string(), *v))).collect()
}

/// `wholeShape(model, def, iid)`: the placement when it is such a shape and its mesh is still the one the recipe made.
pub fn whole_shape(model: &Model, def: &str, iid: f64) -> Option<Whole> {
    let inst = model.defs.get(def)?.insts.get(iid)?;
    let d = model.defs.get(&inst.def)?;
    let sh = d.shape.as_ref()?;
    let mesh = d.mesh.as_ref()?;
    whole_sizes(&sh.id)?;
    if is_stacked(d) || mesh_sig_of(mesh) != sh.sig {
        return None;
    }
    Some(Whole { parent: def.to_string(), iid, d: d.id.clone(), id: sh.id.clone(), sizes: sizes_of(sh) })
}

/// `shared(model, id)`: is the definition placed more than once?
fn shared(model: &Model, id: &str) -> bool {
    model.instance_counts().get(id).is_some_and(|n| *n > 1.0)
}

/// `remake(model, q, sizes, m, carry)`: point the placement at a mesh of the new sizes; other placements of the old one keep it.
/// → the new definition's id.
pub fn remake(model: &mut Model, q: &Whole, sizes: &HashMap<String, f64>, m: M4, carry: fn(&Mesh, &mut Mesh)) -> Option<String> {
    let old = model.defs.get(&q.d)?;
    let (old_mesh, old_name, old_starter) = (old.mesh.clone()?, old.name.clone(), old.starter.clone());
    let sizes = stud_clamp_sizes(&q.id, sizes)?;
    let mut mesh = shape_to_mesh(&make_shape(&q.id, &sizes)?)?;
    carry(&old_mesh, &mut mesh);
    let sig = mesh_sig_of(&mesh);
    let md_id = model.new_mesh_def(mesh, Some(&old_name));
    if let Some(md) = model.defs.get_mut(&md_id) {
        md.shape = Some(ShapeRec { id: q.id.clone(), sizes: ordered(&q.id, &sizes), sig });
        // 0.16 MW.1718: a cutter stays a hole
        if old_starter.is_some() {
            md.starter = old_starter;
        }
    }
    let keep = shared(model, &q.d);
    if let Some(inst) = model.defs.get_mut(&q.parent).and_then(|d| d.insts.get_mut(q.iid)) {
        inst.def = md_id.clone();
        inst.m = m;
    }
    if !keep {
        model.defs.delete(&q.d);
    }
    Some(md_id)
}

fn inst_m(model: &Model, def: &str, iid: f64) -> Option<M4> {
    model.defs.get(def)?.insts.get(iid).map(|i| i.m)
}

fn set_inst_m(model: &mut Model, def: &str, iid: f64, m: M4) {
    if let Some(i) = model.defs.get_mut(def).and_then(|d| d.insts.get_mut(iid)) {
        i.m = m;
    }
}

/// What a scale, a typed size or a group scale did to one brick: `{made}`, `{plain: true}`, `{group: true, …}` or `{left, why}`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WholeOut {
    /// The sizes the brick was made again with, in recipe order.
    pub made: Option<Vec<(String, f64)>>,
    pub plain: bool,
    pub group: bool,
    /// bricks left stretched, and why: `"copies"` or `"worked"`
    pub left: Option<(f64, &'static str)>,
}

impl WholeOut {
    /// The `{nx, ny, plates}` record `wholeSay` / `wholeLine` read.
    pub fn to_result(&self) -> WholeResult {
        let made = self.made.as_ref().map(|s| {
            let g = |k: &str| s.iter().find(|(n, _)| n == k).map(|(_, v)| *v);
            WholeLineSizes { nx: g("nx").unwrap_or(f64::NAN), ny: g("ny").unwrap_or(f64::NAN), plates: g("plates") }
        });
        WholeResult { made, plain: self.plain, group: self.group, left: self.left }
    }
}

/// `wholeScale(model, def, iid, m4, {inGroup})`: `m4` is a scale in `def`'s coordinates. `Some({made})` (made again, the placement's
/// own scale back to 1), `Some({plain})` (the scale turns or shears the shape: the recipe is dropped and the caller scales it as
/// any mesh) or `None` (not such a shape).
pub fn whole_scale(model: &mut Model, def: &str, iid: f64, m4: &M4, in_group: bool) -> Option<WholeOut> {
    let q = whole_shape(model, def, iid)?;
    let big_m = inst_m(model, def, iid)?;
    let factor = [m4[0], m4[5], m4[10]];
    let mut f = [0.0f64; 3];
    for j in 0..3 {
        let c = [big_m[4 * j], big_m[4 * j + 1], big_m[4 * j + 2]];
        let s: [f64; 3] = std::array::from_fn(|i| m4[i] * c[0] + m4[4 + i] * c[1] + m4[8 + i] * c[2]);
        let (nc, ns) = (js::hypot3(c[0], c[1], c[2]), js::hypot3(s[0], s[1], s[2]));
        let cross = js::hypot3(s[1] * c[2] - s[2] * c[1], s[2] * c[0] - s[0] * c[2], s[0] * c[1] - s[1] * c[0]);
        if !(nc > 0.0 && ns > 0.0) || cross > 1e-6 * nc * ns || s[0] * c[0] + s[1] * c[1] + s[2] * c[2] <= 0.0 {
            if shared(model, &q.d) {
                model.make_unique(def, iid).ok()?;
            }
            let now = model.defs.get(def)?.insts.get(iid)?.def.clone();
            if let Some(d) = model.defs.get_mut(&now) {
                d.shape = None;
            }
            return Some(WholeOut { plain: true, ..WholeOut::default() });
        }
        f[j] = ns; // the length wanted, in lengths of the recipe: the placement's own scale counts too
    }
    let sizes = stud_whole_scaled(&q.id, &q.sizes, f)?;
    let before = mesh_bbox(model, &q.d, &big_m);
    let md = remake(model, &q, &sizes, unscaled(&big_m).0, carry_paint)?;
    let now_m = inst_m(model, def, iid)?;
    let after = mesh_bbox(model, &md, &now_m);
    // the point that stays put stays put: each side keeps its share of the distance to it
    // 0.16 MW.1438: in a scaled group the corner nearest the fixed point stays where the group's scale puts it
    let want = if in_group { before.as_ref().map(|b| box_through(m4, b)) } else { None };
    let mut moves = [0.0f64; 3];
    for i in 0..3 {
        let (Some(b), Some(a)) = (&before, &after) else { continue };
        moves[i] = if let Some(w) = &want {
            let d = 1.0 - m4[5 * i];
            let at = if d.abs() > 1e-12 { Some(m4[12 + i] / d) } else { None };
            match at {
                Some(a0) if b.min[i] >= a0 - 1e-9 => w.min[i] - a.min[i],
                Some(a0) if b.max[i] <= a0 + 1e-9 => w.max[i] - a.max[i],
                _ => (w.min[i] + w.max[i] - a.min[i] - a.max[i]) / 2.0,
            }
        } else {
            if (factor[i] - 1.0).abs() < 1e-12 {
                continue;
            }
            let a0 = m4[12 + i] / (1.0 - factor[i]);
            let was = b.max[i] - b.min[i];
            if !(was > 0.0) {
                continue;
            }
            a0 + (b.min[i] - a0) * ((a.max[i] - a.min[i]) / was) - a.min[i]
        };
    }
    set_inst_m(model, def, iid, mmul(&translation(moves), &now_m));
    Some(WholeOut { made: Some(ordered(&q.id, &sizes)), ..WholeOut::default() })
}

/// What `wholeType` gives back: the sizes made, and the lengths the placement's axes had.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    pub made: Vec<(String, f64)>,
    pub len: [f64; 3],
}

/// `wholeType(model, def, iid, axis, size)`: a typed size (axis 0, 1, 2 = the shape's x, y, z; size in metres) → the brick made
/// again, or `None` (not such a shape, or no count along that axis).
pub fn whole_type(model: &mut Model, def: &str, iid: f64, axis: f64, size: f64) -> Option<Typed> {
    let q = whole_shape(model, def, iid)?;
    let k = whole_sizes(&q.id)?.iter().copied().find(|key| {
        (if *key == "plates" {
            2.0
        } else if *key == "ny" {
            0.0
        } else {
            1.0
        }) == axis
    })?;
    // a count was found for this axis: it is 0, 1 or 2
    let axis = if axis == 0.0 {
        0usize
    } else if axis == 1.0 {
        1
    } else {
        2
    };
    let b = model.defs.get(&q.d)?.mesh.as_ref()?.bounds()?;
    let extent = b.max.get(axis)? - b.min.get(axis)?;
    let step = stud_whole_step(k, &StudSizes::from_map(&q.sizes))?;
    let count_now = q.sizes.get(k).copied().unwrap_or(f64::NAN);
    // what stands beyond the counted length (the studs on top) is not counted
    let beyond = js::max(0.0, extent - count_now * step);
    let count = js::max(1.0, js::round((size - beyond) / step));
    let mut want = [1.0f64; 3];
    *want.get_mut(axis)? = count / count_now;
    let sizes = stud_whole_scaled(&q.id, &q.sizes, want)?;
    let cur = inst_m(model, def, iid)?;
    let (m, len) = unscaled(&cur);
    let was = mesh_bbox(model, &q.d, &cur);
    let md = remake(model, &q, &sizes, m, carry_paint)?;
    // the middle of the base stays where it is, as a typed size keeps the middle
    let moved = inst_m(model, def, iid)?;
    let now = mesh_bbox(model, &md, &moved);
    if let (Some(w), Some(n)) = (was, now) {
        let t = [(w.min[0] + w.max[0] - n.min[0] - n.max[0]) / 2.0, (w.min[1] + w.max[1] - n.min[1] - n.max[1]) / 2.0, w.min[2] - n.min[2]];
        set_inst_m(model, def, iid, mmul(&translation(t), &moved));
    }
    Some(Typed { made: ordered(&q.id, &sizes), len })
}

/* ---------- 0.16 MW.1438: a group scaled as a whole ---------- */

/// A group or component placement holding a stud shape somewhere below.
#[derive(Debug, Clone, PartialEq)]
pub struct Top {
    pub parent: String,
    pub iid: f64,
    pub d: String,
}

/// What `holders` finds: the placements asked about that hold a brick, and every definition on the way down (in order of first
/// reach).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Holders {
    pub tops: Vec<Top>,
    pub nodes: Vec<String>,
}

fn holds(model: &Model, d: &str, depth: u32, memo: &mut HashMap<String, bool>) -> bool {
    if let Some(v) = memo.get(d) {
        return *v;
    }
    memo.insert(d.to_string(), false);
    let mut yes = false;
    if depth < 32
        && let Some(def) = model.defs.get(d)
    {
        for (cid, i) in def.insts.iter() {
            let Some(c) = model.defs.get(&i.def) else { continue };
            let hit =
                if c.mesh.is_some() { whole_shape(model, d, cid).is_some() } else { holds(model, &c.id, depth.saturating_add(1), memo) };
            if hit {
                yes = true;
            }
        }
    }
    memo.insert(d.to_string(), yes);
    yes
}

/// `holders(model, def, iids)`: the groups and components under placements `iids` of `def` that hold such a shape somewhere below.
pub fn holders(model: &Model, def: &str, iids: &[f64]) -> Holders {
    let mut memo: HashMap<String, bool> = HashMap::new();
    let mut out = Holders::default();
    let Some(parent) = model.defs.get(def) else { return out };
    for &iid in iids {
        let Some(d) = parent.insts.get(iid).and_then(|i| model.defs.get(&i.def)) else { continue };
        if d.mesh.is_none() && holds(model, &d.id, 1, &mut memo) {
            out.tops.push(Top { parent: def.to_string(), iid, d: d.id.clone() });
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    // walk without recursion: the JS recurses, the order of first reach is the same (depth first, in placement order)
    for t in &out.tops {
        let mut stack: Vec<String> = vec![t.d.clone()];
        while let Some(id) = stack.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            out.nodes.push(id.clone());
            let Some(d) = model.defs.get(&id) else { continue };
            let kids: Vec<String> = d
                .insts
                .values()
                .filter_map(|i| model.defs.get(&i.def))
                .filter(|c| c.mesh.is_none() && memo.get(&c.id).copied().unwrap_or(false))
                .map(|c| c.id.clone())
                .collect();
            // pushed in reverse so that the first placement is walked first
            for k in kids.into_iter().rev() {
                stack.push(k);
            }
        }
    }
    out
}

/// `groupScope(model, def, iids)`: the definitions `groupScale` may change.
pub fn group_scope(model: &Model, def: &str, iids: &[f64]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let add = |s: &str, ids: &mut Vec<String>| {
        if !ids.iter().any(|x| x == s) {
            ids.push(s.to_string());
        }
    };
    for did in holders(model, def, iids).nodes {
        add(&did, &mut ids);
        let Some(d) = model.defs.get(&did) else { continue };
        for (cid, i) in d.insts.iter() {
            if whole_shape(model, &did, cid).is_some() {
                add(&i.def, &mut ids);
            }
        }
    }
    ids
}

/// `bricksUnder(model, d, depth)`: how many bricks are under a definition.
pub fn bricks_under(model: &Model, d: &str, depth: u32) -> f64 {
    let Some(def) = model.defs.get(d) else { return 0.0 };
    def.insts.iter().fold(0.0, |n, (cid, i)| {
        let Some(c) = model.defs.get(&i.def) else { return n };
        n + if c.mesh.is_some() {
            if whole_shape(model, d, cid).is_some() { 1.0 } else { 0.0 }
        } else if depth < 32 {
            bricks_under(model, &c.id, depth.saturating_add(1))
        } else {
            0.0
        }
    })
}

/// What `groupScale` gives back: the placements of `def` it took, and one result per brick (and per left-behind count).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroupOut {
    pub done: Vec<f64>,
    pub bricks: Vec<WholeOut>,
}

struct Place {
    parent: String,
    iid: f64,
    t: Option<M4>,
}

/// `groupScale(model, def, iids, m4)`: the scale `m4` (in `def`'s coordinates) of the groups among placements `iids` that hold
/// bricks: the scale goes into their contents, where each brick is made again in whole studs and plates, and their own placements
/// stay unscaled by it. A component takes it only when every one of its copies is being scaled alike; else its bricks stretch with
/// the copy.
pub fn group_scale(model: &mut Model, def: &str, iids: &[f64], m4: &M4) -> GroupOut {
    let mut out = GroupOut::default();
    let Some(parent) = model.defs.get(def) else { return out };
    if parent.insts.values().any(|i| i.zone) {
        return out;
    }
    let usable: Vec<f64> = iids.iter().copied().filter(|id| !parent.insts.get(*id).is_some_and(|i| i.zone)).collect();
    let h = holders(model, def, &usable);
    let node_set: HashSet<String> = h.nodes.iter().cloned().collect();
    let zoned = h.nodes.iter().any(|id| model.defs.get(id).is_some_and(|d| d.insts.values().any(|i| i.zone)));
    if h.tops.is_empty() || zoned {
        return out;
    }
    let counts = model.instance_counts();
    let mut places: HashMap<String, Vec<Place>> = h.nodes.iter().map(|id| (id.clone(), Vec::new())).collect();
    let mut waiting: HashMap<String, i64> = h.nodes.iter().map(|id| (id.clone(), 0)).collect();
    for id in &h.nodes {
        let Some(d) = model.defs.get(id) else { continue };
        for i in d.insts.values() {
            if let Some(w) = waiting.get_mut(&i.def) {
                *w = w.saturating_add(1);
            }
        }
    }
    // T = the change the placement has to make in its parent's coordinates (None: its parent is left alone)
    for q in &h.tops {
        if let Some(p) = places.get_mut(&q.d) {
            p.push(Place { parent: q.parent.clone(), iid: q.iid, t: Some(*m4) });
        }
        if !out.done.contains(&q.iid) {
            out.done.push(q.iid);
        }
    }
    let mut ready: std::collections::VecDeque<String> =
        h.nodes.iter().filter(|id| waiting.get(*id).copied().unwrap_or(0) == 0).cloned().collect();
    let (mut copies, mut worked) = (0.0f64, 0.0f64);
    while let Some(did) = ready.pop_front() {
        let list = places.remove(&did).unwrap_or_default();
        let ls: Vec<Option<M4>> = list
            .iter()
            .map(|p| {
                let t = p.t?;
                let im = inst_m(model, &p.parent, p.iid)?;
                Some(mmul(&invert(&im), &mmul(&t, &im)))
            })
            .collect();
        let alike = counts.get(&did).is_some_and(|n| *n == list.len() as f64)
            && ls.iter().all(|l| match (l, ls.first().and_then(|x| x.as_ref())) {
                (Some(l), Some(first)) => linear_same(first, l),
                _ => false,
            });
        let is_worked = model.defs.get(&did).is_some_and(|d| worked_out(d, WorkedFlags::default()));
        let big_l: Option<M4> = if alike && !is_worked { ls.first().copied().flatten() } else { None };
        // said once per component, and only where a scale reaches it
        if big_l.is_none() && ls.iter().any(Option::is_some) {
            if alike {
                worked += bricks_under(model, &did, 0);
            } else {
                copies += bricks_under(model, &did, 0);
            }
        }
        let mut inner: Vec<f64> = Vec::new();
        let kids: Vec<(f64, String)> =
            model.defs.get(&did).map(|d| d.insts.iter().map(|(c, i)| (c, i.def.clone())).collect()).unwrap_or_default();
        if let Some(l) = big_l {
            for (cid, cdef) in &kids {
                if node_set.contains(cdef) {
                    if let Some(p) = places.get_mut(cdef) {
                        p.push(Place { parent: did.clone(), iid: *cid, t: Some(l) });
                    }
                    continue;
                }
                match whole_scale(model, &did, *cid, &l, true) {
                    Some(r) if r.made.is_some() => out.bricks.push(WholeOut { group: true, ..r }),
                    Some(r) => {
                        out.bricks.push(WholeOut { group: true, ..r });
                        inner.push(*cid);
                    }
                    None => inner.push(*cid),
                }
            }
        } else {
            for (cid, cdef) in &kids {
                if node_set.contains(cdef)
                    && let Some(p) = places.get_mut(cdef)
                {
                    p.push(Place { parent: did.clone(), iid: *cid, t: None });
                }
            }
        }
        let after: Vec<String> = model.defs.get(&did).map(|d| d.insts.values().map(|i| i.def.clone()).collect()).unwrap_or_default();
        for cdef in after {
            if let Some(w) = waiting.get_mut(&cdef) {
                *w = w.saturating_sub(1);
                if *w == 0 {
                    ready.push_back(cdef);
                }
            }
        }
        if let Some(l) = big_l
            && let Some(d) = model.defs.get_mut(&did)
        {
            let mut sel: Vec<Sel> = d.faces.keys().map(|id| Sel::new("f", id)).collect();
            sel.extend(d.edges.keys().map(|id| Sel::new("e", id)));
            transform_sel(d, &sel, &l);
            for cid in &inner {
                if let Some(i) = d.insts.get_mut(*cid) {
                    i.m = mmul(&l, &i.m);
                }
            }
        }
        // this definition's own placements: what the scale did not go into stays on them
        for p in &list {
            let Some(t) = p.t else { continue };
            let Some(i) = model.defs.get_mut(&p.parent).and_then(|d| d.insts.get_mut(p.iid)) else { continue };
            i.m = match big_l {
                Some(l) => mmul(&t, &mmul(&i.m, &invert(&l))),
                None => mmul(&t, &i.m),
            };
        }
    }
    if copies != 0.0 {
        out.bricks.push(WholeOut { left: Some((copies, "copies")), ..WholeOut::default() });
    }
    if worked != 0.0 {
        out.bricks.push(WholeOut { left: Some((worked, "worked")), ..WholeOut::default() });
    }
    out
}

/* ---------- 0.16 MW.1691: one fit for every studded brick of the design ---------- */

/// One placement of a studded brick: `{def, iid, n (times seen in the design), locked}`.
#[derive(Debug, Clone, PartialEq)]
pub struct StudBrick {
    pub def: String,
    pub iid: f64,
    pub n: f64,
    pub locked: bool,
}

/// `studBricks(model)`: every placement of a studded brick in the design, at any depth.
pub fn stud_bricks(model: &Model) -> Vec<StudBrick> {
    let mut found: Vec<StudBrick> = Vec::new();
    fn walk(model: &Model, def: &str, locked: bool, depth: u32, found: &mut Vec<StudBrick>) {
        let Some(d) = model.defs.get(def) else { return };
        for (iid, inst) in d.insts.iter() {
            let Some(c) = model.defs.get(&inst.def) else { continue };
            let held = locked || lock_of(model, def, iid).is_some();
            if c.mesh.is_some() {
                if !c.shape.as_ref().is_some_and(|s| STUD_IDS.contains(&s.id.as_str())) {
                    continue;
                }
                let at = match found.iter().position(|q| q.def == def && q.iid == iid) {
                    Some(p) => p,
                    None => {
                        found.push(StudBrick { def: def.to_string(), iid, n: 0.0, locked: false });
                        found.len().saturating_sub(1)
                    }
                };
                if let Some(q) = found.get_mut(at) {
                    q.n += 1.0;
                    if held {
                        q.locked = true;
                    }
                }
            } else if depth < 32 {
                walk(model, &c.id, held, depth.saturating_add(1), found);
            }
        }
    }
    walk(model, "root", false, 0, &mut found);
    found
}

/// `asMade(d)`: the mesh is still, point for point, what its recipe makes. `meshSig` (counts and box) alone would miss a stud or
/// an inner point moved by hand, and making such a brick again would throw the edit away.
pub fn as_made(model: &Model, d: &str) -> bool {
    let Some(def) = model.defs.get(d) else { return false };
    let (Some(sh), Some(mesh)) = (&def.shape, &def.mesh) else { return false };
    if is_stacked(def) || mesh_sig_of(mesh) != sh.sig {
        return false;
    }
    let Some(solid) = make_shape(&sh.id, &sizes_of(sh)) else { return false };
    if mesh.vertex_count() != solid.pts.len() || mesh.face_count() != solid.faces.len() {
        return false;
    }
    let mut k = 0usize;
    for v in 0..mesh.nv {
        let Ok(v) = i32::try_from(v) else { return false };
        if mesh.vert_dead(v) {
            continue;
        }
        let p = mesh.pos(v);
        let Some(q) = solid.pts.get(k) else { return false };
        k = k.saturating_add(1);
        if (p[0] - q[0]).abs() > 1e-6 || (p[1] - q[1]).abs() > 1e-6 || (p[2] - q[2]).abs() > 1e-6 {
            return false;
        }
    }
    true
}

/// What `fitAll` counted: bricks given the fit, bricks edited by hand (left as they are) and bricks in a locked folder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FitOut {
    pub given: f64,
    pub edited: f64,
    pub locked: f64,
}

/// `fitAll(model, fit)`: (inside `model.change`) each brick made again with this fit.
pub fn fit_all(model: &mut Model, fit: f64) -> FitOut {
    let mut out = FitOut::default();
    // brick definition id → (placements sharing it), in order of first reach
    let mut copies: Vec<(String, Vec<(String, f64)>)> = Vec::new();
    let mut good: HashMap<String, bool> = HashMap::new();
    for q in stud_bricks(model) {
        let Some(did) = model.defs.get(&q.def).and_then(|d| d.insts.get(q.iid)).map(|i| i.def.clone()) else { continue };
        if q.locked {
            out.locked += q.n;
            continue;
        }
        let ok = match good.get(&did) {
            Some(v) => *v,
            None => {
                let v = as_made(model, &did);
                good.insert(did.clone(), v);
                v
            }
        };
        if !ok {
            out.edited += q.n;
            continue;
        }
        out.given += q.n;
        match copies.iter_mut().find(|(d, _)| *d == did) {
            Some((_, v)) => v.push((q.def.clone(), q.iid)),
            None => copies.push((did, vec![(q.def.clone(), q.iid)])),
        }
    }
    // copies of one brick share its mesh: it is made again once and they all take the new one
    for (did, insts) in copies {
        let Some(sh) = model.defs.get(&did).and_then(|d| d.shape.clone()) else { continue };
        let mut with_fit = sizes_of(&sh);
        with_fit.insert("fit".to_string(), fit);
        let Some(sizes) = stud_clamp_sizes(&sh.id, &with_fit) else { continue };
        let was = sh.sizes.iter().find(|(k, _)| k == "fit").map_or(f64::NAN, |(_, v)| *v);
        if (sizes.get("fit").copied().unwrap_or(f64::NAN) - was).abs() < 1e-12 {
            continue;
        }
        let Some((p0, i0)) = insts.first().cloned() else { continue };
        let Some(m0) = inst_m(model, &p0, i0) else { continue };
        let q = Whole { parent: p0, iid: i0, d: did.clone(), id: sh.id.clone(), sizes: HashMap::new() };
        let Some(md) = remake(model, &q, &sizes, m0, same_paint) else { continue };
        for (p, i) in insts.iter().skip(1) {
            if let Some(inst) = model.defs.get_mut(p).and_then(|d| d.insts.get_mut(*i)) {
                inst.def = md.clone();
            }
        }
        if !model.instance_counts().get(&did).is_some_and(|n| js::truthy(*n)) {
            model.defs.delete(&did);
        }
    }
    out
}
