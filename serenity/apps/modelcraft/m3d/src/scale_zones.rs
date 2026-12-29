//! scale-zones.js (0.15) — protected zones: regions that keep their size while the rest of an object is scaled.
//!
//! A zone is a group placement with `zone: true`; its region is the box of that placement along the axes of the group that
//! is open. When a selection is scaled:
//!   - a point inside a zone that reaches what is scaled moves as one block with the zone: by where the zone's centre goes;
//!   - every other point is scaled as before;
//!   - edges that cross a zone's box are first cut there, so the part inside stays rigid and straight;
//!   - faces that would stop being flat are split into triangles;
//!   - the zone itself moves with its centre and keeps its size.
//!
//! Zones that reach nothing change nothing. Zones that overlap or touch, a scale that would push the object into a zone, and
//! a zone reaching a mesh or a worked-out copy are refused in words ([`ZoneError::Zone`]; the caller's change / preview then
//! keeps the model as it was).
//!
//! Not in this tree: the JS's `scaleSel` first hands bricks and groups of bricks to shapes-shelf-resize.js (`groupScale`,
//! `wholeScale`) and `zoneScope` asks it for the definitions a brick that is made again replaces (`wholeShape`,
//! `groupScope`). Neither file is ported, so [`scale_sel`] treats every selected item as an ordinary one (what the JS does
//! with no brick selected) and [`zone_scope`] takes the brick definitions' ids from its caller.
//!
//! Differences from the JS, none of which changes an answer: a definition is edited as a copy that is put back (the JS edits
//! it in place), and a definition's saved-text cache is dropped when it changes.

use crate::def::{Def, Face, f_add, face_plane, face_tris, v_add};
use crate::edges::{cleanup, split_edge};
use crate::error::Error;
use crate::i18n;
use crate::model::Model;
use crate::model_extra::is_stacked;
use crate::omap::IdSet;
use crate::ops::{Sel, sel_verts, transform_sel};
use crate::vec::{EPS, IDENT, M4, P3, add, apply, dot, frame, invert, len, mmul, norm, sub, to2, translation};

const TOL: f64 = EPS * 10.0;

/// What a scale through zones can fail with.
#[derive(Clone, Debug, PartialEq)]
pub enum ZoneError {
    /// a refusal in words (`e.zone = true` in the JS): the text of one of the `m3d.zone.*` messages
    Zone(String),
    /// anything else the model raised
    Model(Error),
}
impl From<Error> for ZoneError {
    fn from(e: Error) -> Self {
        ZoneError::Model(e)
    }
}
impl core::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ZoneError::Zone(m) => f.write_str(m),
            ZoneError::Model(e) => e.fmt(f),
        }
    }
}
impl core::error::Error for ZoneError {}

fn fail<T>(key: &str, vars: &[(&str, &str)]) -> Result<T, ZoneError> {
    Err(ZoneError::Zone(i18n::t(key, vars)))
}

/// `setZone(def, iids, on)`: switch Protected zone on or off for placements. → how many were changed.
pub fn set_zone(def: &mut Def, iids: &[f64], on: bool) -> usize {
    let mut n = 0;
    for id in iids {
        let Some(i) = def.insts.get_mut(*id) else { continue };
        i.zone = on;
        n += 1;
    }
    n
}

/// `zoneScope(model, def, sel)`: the definitions `scaleSel` may change (for a preview's scope). `bricks` are the definitions
/// the brick code would add first (see the module header).
pub fn zone_scope(model: &Model, def: &str, sel: &[Sel], bricks: &[String]) -> Vec<String> {
    let mut ids: Vec<String> = vec![def.to_string()];
    let put = |ids: &mut Vec<String>, id: &str| {
        if !ids.iter().any(|x| x == id) {
            ids.push(id.to_string());
        }
    };
    for b in bricks {
        put(&mut ids, b);
    }
    // without a zone anywhere only def changes: a live preview then rebuilds nothing below it
    if !model.defs.values().any(|d| d.insts.values().any(|i| i.zone)) {
        return ids;
    }
    fn down(model: &Model, ids: &mut Vec<String>, d: &Def, depth: u32) {
        for i in d.insts.values() {
            if let Some(c) = model.def(&i.def)
                && !ids.iter().any(|x| *x == c.id)
                && depth < 32
            {
                ids.push(c.id.clone());
                down(model, ids, c, depth + 1);
            }
        }
    }
    let Some(d0) = model.def(def) else { return ids };
    for s in sel {
        if s.t != "i" {
            continue;
        }
        let Some(c) = d0.insts.get(s.id).and_then(|i| model.def(&i.def)) else { continue };
        put(&mut ids, &c.id);
        down(model, &mut ids, c, 1);
    }
    ids
}

/// A zone placement that can matter: its box in the open group's axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub parent: String,
    pub iid: f64,
    pub min: P3,
    pub max: P3,
    pub c: P3,
    pub name: String,
    /// the block it holds once it has moved (set when a scale starts)
    pub moved: Option<(P3, P3)>,
}

/// `findZones(model, def, sel)`: every zone placement that can matter: siblings in `def` and zones inside the selected
/// objects, with boxes in def's axes.
pub fn find_zones(model: &Model, def: &str, sel: &[Sel]) -> Vec<Zone> {
    let mut out = Vec::new();
    let take = |out: &mut Vec<Zone>, parent: &str, iid: f64, inst: &crate::def::Inst, world: &M4| {
        let Some(d) = model.def(&inst.def) else { return };
        if let Some(b) = model.bbox(&d.id, world) {
            let c = [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0];
            let name = inst.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| d.name.clone());
            out.push(Zone { parent: parent.to_string(), iid, min: b.min, max: b.max, c, name, moved: None });
        }
    };
    let Some(d0) = model.def(def) else { return out };
    for (iid, inst) in d0.insts.iter() {
        if inst.zone {
            take(&mut out, def, iid, inst, &inst.m);
        }
    }
    fn down(
        model: &Model,
        d: &Def,
        w: &M4,
        depth: u32,
        out: &mut Vec<Zone>,
        take: &dyn Fn(&mut Vec<Zone>, &str, f64, &crate::def::Inst, &M4),
    ) {
        if depth > 32 {
            return;
        }
        for (iid, inst) in d.insts.iter() {
            let m = mmul(w, &inst.m);
            if inst.zone {
                take(out, &d.id, iid, inst, &m);
            } else if let Some(c) = model.def(&inst.def) {
                down(model, c, &m, depth + 1, out, take);
            }
        }
    }
    for s in sel {
        if s.t != "i" {
            continue;
        }
        let Some(inst) = d0.insts.get(s.id) else { continue };
        if inst.zone {
            continue;
        }
        if let Some(d) = model.def(&inst.def) {
            down(model, d, &inst.m, 1, &mut out, &take);
        }
    }
    out
}

fn inside(z: &Zone, p: P3) -> bool {
    (0..3).all(|k| p[k] >= z.min[k] - TOL && p[k] <= z.max[k] + TOL)
}

/// Inside the block a zone holds once it has moved.
fn strictly(z: &Zone, q: P3) -> bool {
    let (lo, hi) = z.moved.unwrap_or((z.min, z.max));
    (0..3).all(|k| q[k] > lo[k] + TOL && q[k] < hi[k] - TOL)
}

/// `boxCuts(z, p, q)`: the parameters (0…1, ascending, away from the ends) where segment p→q enters and leaves a zone's box.
pub fn box_cuts(z: &Zone, p: P3, q: P3) -> Vec<f64> {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for k in 0..3 {
        let d = q[k] - p[k];
        let (lo, hi) = (z.min[k], z.max[k]);
        if d.abs() <= TOL {
            if p[k] < lo - TOL || p[k] > hi + TOL {
                return Vec::new();
            }
            continue;
        }
        let (mut a, mut b) = ((lo - p[k]) / d, (hi - p[k]) / d);
        if a > b {
            core::mem::swap(&mut a, &mut b);
        }
        t0 = crate::js::max(t0, a);
        t1 = crate::js::min(t1, b);
        if t0 > t1 {
            return Vec::new();
        }
    }
    let l = len(sub(q, p));
    let all = [t0, t1];
    all.iter()
        .enumerate()
        .filter(|(i, s)| **s * l > TOL && (1.0 - **s) * l > TOL && (*i == 0 || (**s - all[0]) * l > TOL))
        .map(|(_, s)| *s)
        .collect()
}

/// `reaches(model, z, d, W, depth)`: does zone z take any point of definition d (placed with world matrix W, everything below
/// it too)?
fn reaches(model: &Model, z: &Zone, d: &Def, w: &M4, depth: u32) -> bool {
    if d.mesh.is_some() {
        return model.bbox(&d.id, w).is_some_and(|b| (0..3).all(|k| b.min[k] <= z.max[k] + TOL && b.max[k] >= z.min[k] - TOL));
    }
    let p: Vec<(f64, P3)> = d.verts.iter().map(|(id, p)| (id, apply(w, *p))).collect();
    let at = |v: f64| p.iter().find(|(id, _)| *id == v).map(|(_, q)| *q);
    if p.iter().any(|(_, q)| inside(z, *q)) {
        return true;
    }
    for e in d.edges.values() {
        // `boxCuts(z, P.get(e.a), P.get(e.b))` on a missing point throws in the JS
        let (a, b) = (at(e.a).unwrap_or([f64::NAN; 3]), at(e.b).unwrap_or([f64::NAN; 3]));
        if !box_cuts(z, a, b).is_empty() {
            return true;
        }
    }
    if depth < 32 {
        for i in d.insts.values() {
            if i.zone {
                continue;
            }
            if let Some(c) = model.def(&i.def)
                && reaches(model, z, c, &mmul(w, &i.m), depth + 1)
            {
                return true;
            }
        }
    }
    false
}

fn sel_reaches(model: &Model, z: &Zone, def: &Def, sel: &[Sel], vs: &IdSet) -> bool {
    for v in vs.iter() {
        if def.verts.get(v).is_some_and(|p| inside(z, *p)) {
            return true;
        }
    }
    for e in def.edges.values() {
        if vs.has(e.a)
            && vs.has(e.b)
            && let (Some(a), Some(b)) = (def.verts.get(e.a), def.verts.get(e.b))
            && !box_cuts(z, *a, *b).is_empty()
        {
            return true;
        }
    }
    for s in sel {
        if s.t != "i" {
            continue;
        }
        let Some(inst) = def.insts.get(s.id) else { continue };
        if inst.zone {
            continue;
        }
        if let Some(d) = model.def(&inst.def)
            && reaches(model, z, d, &inst.m, 0)
        {
            return true;
        }
    }
    false
}

/// Where a point goes: its place, and the zone holding it (an index into the zones).
#[derive(Clone, Copy, Debug)]
struct Mapped {
    p: P3,
    z: Option<usize>,
}
struct Ctx {
    zones: Vec<Zone>,
    m4: M4,
}
impl Ctx {
    fn shift(&self, z: &Zone) -> P3 {
        sub(apply(&self.m4, z.c), z.c)
    }
    /// `map(p, force)`: `force` keeps a curve's points with their curve.
    fn map(&self, p: P3, force: Option<Option<usize>>) -> Mapped {
        let z = match force {
            Some(f) => f,
            None => self.zones.iter().position(|q| inside(q, p)),
        };
        match z {
            Some(i) => Mapped { p: add(p, self.shift(&self.zones[i])), z },
            None => Mapped { p: apply(&self.m4, p), z: None },
        }
    }
}

fn holes_inside(def: &Def, f: &Face, n: P3) -> bool {
    let fr = frame(norm(n));
    let pt = |v: f64| to2(&fr, def.verts.get(v).copied().unwrap_or([f64::NAN; 3]));
    let outer: Vec<[f64; 2]> = f.loops.first().map(|l| l.iter().map(|v| pt(*v)).collect()).unwrap_or_default();
    f.loops.iter().skip(1).all(|l| {
        l.iter().all(|v| {
            let p = pt(*v);
            let mut c = false;
            let mut j = outer.len().wrapping_sub(1);
            for i in 0..outer.len() {
                let (a, b) = (outer[i], outer[j]);
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
                    c = !c;
                }
                j = i;
            }
            c
        })
    })
}

/// `mapVerts(def, vs, W, map, zones)`: cut the edges among `vs` where they cross a zone, move the points, triangulate what
/// stops being flat.
fn map_verts(def: &mut Def, vs: &mut IdSet, w: &M4, ctx: &Ctx) -> Result<(), ZoneError> {
    if vs.is_empty() {
        return Ok(());
    }
    let wi = invert(w);
    let pos = |def: &Def, v: f64| apply(w, def.verts.get(v).copied().unwrap_or([f64::NAN; 3]));
    // 1 cut the edges at the zone boxes
    for eid in def.edges.key_vec() {
        let Some(e) = def.edges.get(eid) else { continue };
        let (ea, eb) = (e.a, e.b);
        if !vs.has(ea) || !vs.has(eb) {
            continue;
        }
        let (a, b) = (pos(def, ea), pos(def, eb));
        let mut cuts: Vec<f64> = ctx.zones.iter().flat_map(|z| box_cuts(z, a, b)).collect();
        cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
        let mut at = eid;
        let end = eb;
        for s in cuts {
            let v = v_add(def, apply(&wi, add(a, [(b[0] - a[0]) * s, (b[1] - a[1]) * s, (b[2] - a[2]) * s])));
            split_edge(def, at, v);
            vs.add(v);
            let from = v;
            for (id, x) in def.edges.iter() {
                if (x.a == from && x.b == end) || (x.a == end && x.b == from) {
                    at = id;
                }
            }
        }
    }
    // a scale may not push a scaled point into a held block
    for v in vs.iter() {
        let q = ctx.map(pos(def, v), None);
        if q.z.is_none() && ctx.zones.iter().any(|z| strictly(z, q.p)) {
            return fail("m3d.zone.too_small", &[]);
        }
    }
    // 2 the triangles as they are now, then move
    let touched: Vec<(f64, Face)> =
        def.faces.iter().filter(|(_, f)| f.loops.iter().any(|l| l.iter().any(|v| vs.has(*v)))).map(|(id, f)| (id, f.clone())).collect();
    let before: Vec<(f64, Vec<[f64; 3]>)> = touched.iter().map(|(id, f)| (*id, face_tris(def, f))).collect();
    let to: Vec<(f64, Mapped)> = vs.iter().map(|v| (v, ctx.map(pos(def, v), None))).collect();
    let to_of = |v: f64| to.iter().find(|(id, _)| *id == v).map(|(_, m)| *m);
    // an edge between a held point and a scaled one may not turn round
    for e in def.edges.values() {
        if !vs.has(e.a) || !vs.has(e.b) {
            continue;
        }
        let (a, b) = (pos(def, e.a), pos(def, e.b));
        let (Some(ta), Some(tb)) = (to_of(e.a), to_of(e.b)) else { continue };
        if ta.z == tb.z {
            continue;
        }
        for k in 0..3 {
            if (b[k] - a[k] > TOL && tb.p[k] - ta.p[k] < TOL) || (b[k] - a[k] < -TOL && tb.p[k] - ta.p[k] > -TOL) {
                return fail("m3d.zone.too_small", &[]);
            }
        }
    }
    for (v, q) in &to {
        def.verts.set(*v, apply(&wi, q.p));
    }
    // 3 curves: moved whole they keep their points; stretched in part they are no longer editable
    let cids: Vec<String> = def.splines.keys().cloned().collect();
    for cid in cids {
        let mut ids: Vec<f64> = Vec::new();
        for e in def.edges.values().filter(|e| e.curve.as_deref() == Some(cid.as_str())) {
            for v in [e.a, e.b] {
                if !ids.contains(&v) {
                    ids.push(v);
                }
            }
        }
        if !ids.iter().any(|v| vs.has(*v)) {
            continue;
        }
        let z = to_of(ids[0]).map(|m| m.z);
        if let Some(z) = z
            && ids.iter().all(|v| vs.has(*v) && to_of(*v).map(|m| m.z) == Some(z))
        {
            if let Some(sp) = def.splines.get_mut(&cid) {
                sp.pts = sp.pts.iter().map(|p| apply(&wi, ctx.map(apply(w, *p), Some(z)).p)).collect();
            }
        } else {
            def.splines.delete(&cid);
        }
    }
    // 4 faces: a hole must stay inside its face; a face bent out of its plane folds into triangles
    for (fid, _) in &touched {
        let Some(f) = def.faces.get(*fid).cloned() else { continue };
        let pl = face_plane(def, &f);
        let nl = len(pl.n);
        let flat = nl != 0.0
            && f.loops
                .iter()
                .all(|l| l.iter().all(|v| (dot(pl.n, def.verts.get(*v).copied().unwrap_or([f64::NAN; 3])) - pl.d).abs() <= TOL * nl));
        if flat {
            if f.loops.len() > 1 && !holes_inside(def, &f, pl.n) {
                return fail("m3d.zone.too_small", &[]);
            }
            continue;
        }
        def.faces.delete(*fid);
        if let Some((_, tris)) = before.iter().find(|(id, _)| id == fid) {
            for tri in tris {
                f_add(def, vec![tri.to_vec()], f.color.clone(), None, f.hidden);
            }
        }
    }
    cleanup(def);
    Ok(())
}

/// Run `f` on a copy of definition `id` and put it back (its saved-text cache dropped), as `get_mut` would let the JS edit it.
fn edit_def<T>(model: &mut Model, id: &str, f: impl FnOnce(&mut Def) -> Result<T, ZoneError>) -> Result<Option<T>, ZoneError> {
    let Some(mut d) = model.defs.get(id).cloned() else { return Ok(None) };
    d.cache = None;
    let r = f(&mut d)?;
    model.defs.set(id.to_string(), d);
    Ok(Some(r))
}
fn set_inst_m(model: &mut Model, def: &str, iid: f64, m: M4) {
    if let Some(i) = model.defs.get_mut(def).and_then(|d| d.insts.get_mut(iid)) {
        i.m = m;
    }
}

/// `mapInst(model, parent, iid, W, ctx, depth)`: an instance in `parent` (parent's coordinates → the open group's: W) that a
/// zone reaches, or not.
fn map_inst(model: &mut Model, parent: &str, iid: f64, w: &M4, ctx: &Ctx, depth: u32) -> Result<(), ZoneError> {
    let Some(inst) = model.def(parent).and_then(|d| d.insts.get(iid)).cloned() else { return Err(Error::Type.into()) };
    let Some(d) = model.def(&inst.def).cloned() else { return Ok(()) };
    let m = mmul(w, &inst.m);
    let wi = invert(w);
    let hit: Vec<usize> = (0..ctx.zones.len()).filter(|i| reaches(model, &ctx.zones[*i], &d, &m, 0)).collect();
    if hit.is_empty() {
        set_inst_m(model, parent, iid, mmul(&wi, &mmul(&ctx.m4, &m)));
        return Ok(());
    }
    let Some(bb) = model.bbox(&d.id, &m) else { return Err(Error::Type.into()) };
    if let Some(i) = hit.iter().find(|i| inside(&ctx.zones[**i], bb.min) && inside(&ctx.zones[**i], bb.max)) {
        let sh = ctx.shift(&ctx.zones[*i]);
        set_inst_m(model, parent, iid, mmul(&wi, &mmul(&translation(sh), &m)));
        return Ok(());
    }
    if d.mesh.is_some() {
        return fail("m3d.zone.mesh", &[("name", &d.name)]);
    }
    if d.dyn_.is_some() || is_stacked(&d) {
        return fail("m3d.zone.worked_out", &[("name", &d.name)]);
    }
    if depth > 32 {
        return Ok(());
    }
    // this placement alone changes: a definition other placements use is copied first
    if model.instance_counts().get(&d.id).copied().unwrap_or(0.0) > 1.0 {
        model.make_unique(parent, iid)?;
    }
    let Some(own_id) = model.def(parent).and_then(|p| p.insts.get(iid)).map(|i| i.def.clone()) else { return Err(Error::Type.into()) };
    let Some(own) = model.def(&own_id).cloned() else { return Err(Error::Type.into()) };
    for cid in own.insts.key_vec() {
        let Some(child) = model.def(&own_id).and_then(|o| o.insts.get(cid)).cloned() else { continue };
        if !child.zone {
            map_inst(model, &own_id, cid, &m, ctx, depth + 1)?;
            continue;
        }
        // a zone inside the object moves with its centre, in this group's coordinates
        let Some(b) = model.def(&child.def).and_then(|cd| model.bbox(&cd.id, &mmul(&m, &child.m))) else { continue };
        let c = [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0];
        let z = ctx.zones.iter().find(|q| (0..3).all(|k| (q.c[k] - c[k]).abs() <= TOL));
        let moved = match z {
            Some(z) => translation(ctx.shift(z)),
            None => ctx.m4,
        };
        set_inst_m(model, &own_id, cid, mmul(&invert(&m), &mmul(&moved, &mmul(&m, &child.m))));
    }
    edit_def(model, &own_id, |od| {
        let mut vs = IdSet::from_iter_ids(od.verts.keys());
        map_verts(od, &mut vs, &m, ctx)
    })?;
    Ok(())
}

/// `scaleSel(model, def, sel, m4)`: `m4` = the scale in def's coordinates; without a reaching zone it is `transformSel`.
/// (The JS first gives bricks to shapes-shelf-resize.js; see the module header.)
pub fn scale_sel(model: &mut Model, def: &str, sel: &[Sel], m4: &M4) -> Result<(), ZoneError> {
    if sel.is_empty() {
        return Ok(());
    }
    scale_rest(model, def, sel, m4)
}

fn scale_rest(model: &mut Model, def: &str, sel: &[Sel], m4: &M4) -> Result<(), ZoneError> {
    let is_zone = |model: &Model, s: &Sel| s.t == "i" && model.def(def).and_then(|d| d.insts.get(s.id)).is_some_and(|i| i.zone);
    let picked: Vec<Sel> = sel.iter().filter(|s| is_zone(model, s)).cloned().collect();
    let others: Vec<Sel> = sel.iter().filter(|s| !is_zone(model, s)).cloned().collect();
    let plain = |model: &mut Model, sel: &[Sel]| {
        if let Some(d) = model.defs.get_mut(def) {
            d.cache = None;
            transform_sel(d, sel, m4);
        }
        Ok(())
    };
    // zones scaled on their own are being resized: an ordinary scale
    if !others.iter().any(|s| s.t == "e" || s.t == "f" || s.t == "i") {
        return plain(model, sel);
    }
    let Some(d0) = model.def(def) else { return Err(Error::Type.into()) };
    let mut vs = sel_verts(d0, &others);
    let mut zones: Vec<Zone> = find_zones(model, def, &others).into_iter().filter(|z| sel_reaches(model, z, d0, &others, &vs)).collect();
    if zones.is_empty() {
        return plain(model, sel);
    }
    for i in 0..zones.len() {
        for j in (i + 1)..zones.len() {
            let (a, b) = (&zones[i], &zones[j]);
            if (0..3).all(|k| a.min[k] <= b.max[k] + TOL && b.min[k] <= a.max[k] + TOL) {
                return if a.name == b.name {
                    fail("m3d.zone.overlap_copies", &[("a", &a.name)])
                } else {
                    fail("m3d.zone.overlap", &[("a", &a.name), ("b", &b.name)])
                };
            }
        }
    }
    for z in &mut zones {
        let sh = sub(apply(m4, z.c), z.c);
        z.moved = Some((add(z.min, sh), add(z.max, sh)));
    }
    let ctx = Ctx { zones, m4: *m4 };
    // selected zones move as blocks too (their boxes are read before anything moves)
    let mut carried: Vec<f64> = Vec::new();
    for z in ctx.zones.iter().filter(|z| z.parent == def) {
        if !carried.contains(&z.iid) {
            carried.push(z.iid);
        }
    }
    for s in &picked {
        if carried.contains(&s.id) {
            continue;
        }
        let Some(inst) = model.def(def).and_then(|d| d.insts.get(s.id)).cloned() else { return Err(Error::Type.into()) };
        let b = model.def(&inst.def).and_then(|d| model.bbox(&d.id, &inst.m));
        if let Some(b) = b {
            let c = [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0];
            set_inst_m(model, def, s.id, mmul(&translation(sub(apply(m4, c), c)), &inst.m));
        }
    }
    edit_def(model, def, |d| map_verts(d, &mut vs, &IDENT, &ctx))?;
    for s in &others {
        if s.t == "i" {
            map_inst(model, def, s.id, &IDENT, &ctx, 1)?;
        }
    }
    for id in &carried {
        let Some(inst) = model.def(def).and_then(|d| d.insts.get(*id)).cloned() else { return Err(Error::Type.into()) };
        let Some(z) = ctx.zones.iter().find(|q| q.parent == def && q.iid == *id) else { return Err(Error::Type.into()) };
        set_inst_m(model, def, *id, mmul(&translation(ctx.shift(z)), &inst.m));
    }
    Ok(())
}
