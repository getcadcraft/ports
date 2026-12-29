//! scale-each.js (0.13 MW.66) and scale-nu.js (0.8 SU.934) — Scale each: resize every selected object about its own
//! middle (one factor for all, a random factor between two from a seed, or a factor that grows along a direction or
//! away from a point), and scale by typed factors per axis about a point. The factor text is [`crate::scale_factors`].
//!
//! Protected zones (scale-zones.js, [`crate::scale_zones`]) are honoured: a scale goes through `scaleSel` and the undo scope
//! is `zoneScope`, which is the open group alone when the model has no zone. A refusal in words comes back as the
//! model's own error carrying the same text.

use crate::model::Model;
use crate::ops::Sel;
use crate::scale_factors::parse_factor;
use crate::scale_zones::{ZoneError, scale_sel, zone_scope};
use crate::vec::{BBox, M4, P3, mmul, translation};

pub const ANCHORS: [&str; 3] = ["center", "base", "origin"];

/// `mulberry(seed)` of scale-each.js: `a = (Number(seed) | 0) >>> 0`, then mulberry32.
pub struct Mulberry {
    a: u32,
}
pub fn mulberry(seed: f64) -> Mulberry {
    let n = if seed.is_finite() { (seed.trunc().rem_euclid(4294967296.0)) as u32 } else { 0 };
    Mulberry { a: n }
}
impl Mulberry {
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B_79F5);
        let mut t = self.a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}

/// A factor given as a number or as text (`1.2`, `"120 %"`, `"+20 %"`), or not given.
#[derive(Clone, Debug, PartialEq)]
pub enum FactorArg {
    Unset,
    Num(f64),
    Text(String),
}
/// `factorOf(v)`: a number above 0, or the text read by `parseFactor`; `None` when it is neither.
pub fn factor_of(v: &FactorArg) -> Option<f64> {
    match v {
        FactorArg::Num(x) => {
            if x.is_finite() && *x > 0.0 {
                Some(*x)
            } else {
                None
            }
        }
        FactorArg::Text(s) => parse_factor(s),
        FactorArg::Unset => None,
    }
}

/// What `scaleEachPlan` reads of an object.
#[derive(Clone, Debug, PartialEq)]
pub struct EachObject {
    pub id: String,
    pub kind: char,
    pub sel: Vec<Sel>,
    pub min: P3,
    pub max: P3,
    pub origin: P3,
}

/// The options of Scale each.
#[derive(Clone, Debug)]
pub struct EachOpts {
    pub mode: Option<String>,
    pub from: FactorArg,
    pub to: FactorArg,
    pub seed: Option<f64>,
    pub direction: Option<[P3; 2]>,
    pub radial: Option<P3>,
    pub axes: Option<String>,
    pub anchor: Option<String>,
}
impl Default for EachOpts {
    fn default() -> Self {
        Self {
            mode: None,
            from: FactorArg::Unset,
            to: FactorArg::Unset,
            seed: None,
            direction: None,
            radial: None,
            axes: None,
            anchor: None,
        }
    }
}

/// One factor triple and anchor per object (`scaleEachPlan` element).
#[derive(Clone, Debug, PartialEq)]
pub struct EachPlan {
    pub id: String,
    pub factors: [f64; 3],
    pub anchor: P3,
}

/// `anchorPoint(box, kind)`: 'center' · 'min' (the lowest corner) · 'base' (middle of the bottom) · 'origin'.
pub fn anchor_point(min: P3, max: P3, kind: &str) -> P3 {
    match kind {
        "origin" => [0.0, 0.0, 0.0],
        "min" => min,
        "base" => [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, min[2]],
        _ => [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0],
    }
}

/// `scaleEachPlan(objects, opts)`; the `Err` texts are the JS `Error` messages.
pub fn scale_each_plan(objects: &[EachObject], o: &EachOpts) -> Result<Vec<EachPlan>, String> {
    let mode = o.mode.as_deref().filter(|m| !m.is_empty()).unwrap_or("same");
    if !["same", "random", "gradient"].contains(&mode) {
        return Err("mode".into());
    }
    let kind = o.anchor.as_deref().filter(|a| ANCHORS.contains(a)).unwrap_or("center");
    let from_arg = if o.from == FactorArg::Unset { FactorArg::Num(1.0) } else { o.from.clone() };
    let to_arg = if o.to != FactorArg::Unset { o.to.clone() } else { from_arg.clone() };
    let (from, to) = (factor_of(&from_arg), factor_of(&to_arg));
    let (Some(from), Some(to)) = (from, to) else { return Err("scale factors must be above 0".into()) };
    let axes = |f: f64| if o.axes.as_deref() == Some("height") { [1.0, 1.0, f] } else { [f, f, f] };
    let anchors: Vec<P3> = objects.iter().map(|ob| if kind == "origin" { ob.origin } else { anchor_point(ob.min, ob.max, kind) }).collect();
    let f: Vec<f64> = match mode {
        "same" => objects.iter().map(|_| from).collect(),
        "random" => {
            let mut r = mulberry(o.seed.unwrap_or(1.0));
            objects.iter().map(|_| from + r.next() * (to - from)).collect()
        }
        _ => {
            let mut d: Option<Vec<f64>> = None;
            if let Some(dir) = &o.direction {
                let v = [dir[1][0] - dir[0][0], dir[1][1] - dir[0][1], dir[1][2] - dir[0][2]];
                let vv = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
                if vv > 0.0 {
                    d = Some(
                        anchors
                            .iter()
                            .map(|a| ((a[0] - dir[0][0]) * v[0] + (a[1] - dir[0][1]) * v[1] + (a[2] - dir[0][2]) * v[2]) / vv.sqrt())
                            .collect(),
                    );
                }
            } else if let Some(p) = &o.radial {
                d = Some(anchors.iter().map(|a| cc_m3d_hypot3(a[0] - p[0], a[1] - p[1], a[2] - p[2])).collect());
            }
            let Some(d) = d else { return Err("a gradient needs a direction or a point".into()) };
            let lo = d.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = d.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            d.iter().map(|x| if hi - lo > 1e-12 { from + ((x - lo) / (hi - lo)) * (to - from) } else { from }).collect()
        }
    };
    Ok(objects.iter().enumerate().map(|(i, ob)| EachPlan { id: ob.id.clone(), factors: axes(f[i]), anchor: anchors[i] }).collect())
}

fn cc_m3d_hypot3(a: f64, b: f64, c: f64) -> f64 {
    crate::js::hypot3(a, b, c)
}

/// `gradientChoice(objects, kind)`: where a gradient runs → `(direction, radial)`.
pub fn gradient_choice(objects: &[EachObject], kind: &str) -> (Option<[P3; 2]>, Option<P3>) {
    let mids: Vec<P3> =
        objects.iter().map(|o| [(o.min[0] + o.max[0]) / 2.0, (o.min[1] + o.max[1]) / 2.0, (o.min[2] + o.max[2]) / 2.0]).collect();
    match kind {
        "x" => return (Some([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]), None),
        "y" => return (Some([[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]]), None),
        "z" => return (Some([[0.0, 0.0, 0.0], [0.0, 0.0, 1.0]]), None),
        _ => {}
    }
    let mut c = [0.0; 3];
    for (i, ci) in c.iter_mut().enumerate() {
        let lo = mids.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
        let hi = mids.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max);
        *ci = (lo + hi) / 2.0;
    }
    if kind == "radial" {
        return (None, Some(c));
    }
    let far = |from: P3| -> P3 {
        let mut best = (-1.0f64, from);
        for p in &mids {
            let d = cc_m3d_hypot3(p[0] - from[0], p[1] - from[1], p[2] - from[2]);
            if d > best.0 {
                best = (d, *p);
            }
        }
        best.1
    };
    let a = far(far(c));
    let b = far(a);
    let first = if a[0] != b[0] {
        if a[0] < b[0] { [a, b] } else { [b, a] }
    } else if a[1] != b[1] {
        if a[1] < b[1] { [a, b] } else { [b, a] }
    } else if a[2] <= b[2] {
        [a, b]
    } else {
        [b, a]
    };
    (Some(first), None)
}

/// `selectionBox(model, path, sel)`: the box of the selected edges, faces and placements in the open group's axes.
pub fn selection_box(model: &Model, path: &[f64], sel: &[Sel]) -> Option<BBox> {
    let ctx = model.context(path)?;
    let def = model.defs.get(&ctx.def)?;
    let mut bb: Option<BBox> = None;
    let mut put = |p: P3| match bb.as_mut() {
        None => bb = Some(BBox { min: p, max: p }),
        Some(b) => {
            for i in 0..3 {
                b.min[i] = b.min[i].min(p[i]);
                b.max[i] = b.max[i].max(p[i]);
            }
        }
    };
    for s in sel.iter().filter(|s| s.t == "e" || s.t == "f" || s.t == "i") {
        if s.t == "e" {
            if let Some(e) = def.edges.get(s.id) {
                put(def.v(e.a));
                put(def.v(e.b));
            }
        } else if s.t == "f" {
            if let Some(f) = def.faces.get(s.id) {
                for l in &f.loops {
                    for v in l {
                        put(def.v(*v));
                    }
                }
            }
        } else if let Some(inst) = def.insts.get(s.id) {
            if let Some(ib) = model.bbox(&inst.def, &inst.m) {
                put(ib.min);
                put(ib.max);
            }
        }
    }
    bb
}

/// `eachObjects(model, path, sel)`: the placements and the connected closed loose solids in the open group, and
/// how many loose faces are left out.
pub fn each_objects(model: &Model, path: &[f64], sel: &[Sel]) -> (Vec<EachObject>, f64) {
    let mut objects: Vec<EachObject> = Vec::new();
    let mut loose = 0.0;
    let Some(ctx) = model.context(path) else { return (objects, loose) };
    let Some(def) = model.defs.get(&ctx.def) else { return (objects, loose) };
    for s in sel {
        if s.t != "i" {
            continue;
        }
        if let Some(inst) = def.insts.get(s.id) {
            if let Some(b) = model.bbox(&inst.def, &inst.m) {
                objects.push(EachObject {
                    id: format!("i{}", crate::js::num_str(s.id)),
                    kind: 'i',
                    sel: vec![Sel::new("i", s.id)],
                    min: b.min,
                    max: b.max,
                    origin: [inst.m[12], inst.m[13], inst.m[14]],
                });
            }
        }
    }
    let fids: Vec<f64> = sel.iter().filter(|s| s.t == "f" && def.faces.has(s.id)).map(|s| s.id).collect();
    let seg_key = |a: f64, b: f64| -> (u64, u64) { crate::def::key(a, b) };
    let segs = |id: f64| -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        if let Some(f) = def.faces.get(id) {
            for l in &f.loops {
                for (i, v) in l.iter().enumerate() {
                    out.push(seg_key(*v, l[(i + 1) % l.len()]));
                }
            }
        }
        out
    };
    let n = fids.len();
    let index_of = |id: f64| fids.iter().position(|x| *x == id);
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            let g = parent[parent[x]];
            parent[x] = g;
            x = parent[x];
        }
        x
    }
    let mut by_edge: std::collections::HashMap<(u64, u64), usize> = std::collections::HashMap::new();
    for (i, id) in fids.iter().enumerate() {
        for k in segs(*id) {
            if let Some(&other) = by_edge.get(&k) {
                let (ri, ro) = (find(&mut parent, i), find(&mut parent, other));
                parent[ri] = ro;
            } else {
                by_edge.insert(k, i);
            }
        }
    }
    let mut groups: Vec<(usize, Vec<f64>)> = Vec::new();
    for (i, id) in fids.iter().enumerate() {
        let r = find(&mut parent, i);
        match groups.iter_mut().find(|g| g.0 == r) {
            Some(g) => g.1.push(*id),
            None => groups.push((r, vec![*id])),
        }
    }
    let _ = index_of;
    for (r, ids) in groups {
        let mut count: Vec<((u64, u64), usize)> = Vec::new();
        for id in &ids {
            for k in segs(*id) {
                match count.iter_mut().find(|c| c.0 == k) {
                    Some(c) => c.1 += 1,
                    None => count.push((k, 1)),
                }
            }
        }
        let closed = ids.len() >= 4 && count.iter().all(|c| c.1 == 2);
        if !closed {
            loose += ids.len() as f64;
            continue;
        }
        let fs: Vec<Sel> = ids.iter().map(|id| Sel::new("f", *id)).collect();
        if let Some(b) = selection_box(model, path, &fs) {
            objects.push(EachObject {
                id: format!("f{}", crate::js::num_str(fids[r])),
                kind: 'f',
                sel: fs,
                min: b.min,
                max: b.max,
                origin: [0.0, 0.0, 0.0],
            });
        }
    }
    (objects, loose)
}

fn scale_matrix(a: P3, fs: [f64; 3]) -> M4 {
    let s = [fs[0], 0.0, 0.0, 0.0, 0.0, fs[1], 0.0, 0.0, 0.0, 0.0, fs[2], 0.0, 0.0, 0.0, 0.0, 1.0];
    mmul(&translation(a), &mmul(&s, &translation([-a[0], -a[1], -a[2]])))
}

fn apply_plan(m: &mut Model, path: &[f64], objects: &[EachObject], plan: &[EachPlan]) -> crate::Res<()> {
    let Some(did) = m.context(path).map(|c| c.def) else { return Err(crate::Error::Type) };
    for p in plan {
        let Some(o) = objects.iter().find(|o| o.id == p.id) else { continue };
        let m4 = scale_matrix(p.anchor, p.factors);
        scale_sel(m, &did, &o.sel, &m4).map_err(model_error)?;
    }
    Ok(())
}

/// A scale's refusal as the model's error (the words are the same).
fn model_error(e: ZoneError) -> crate::Error {
    match e {
        ZoneError::Zone(text) => crate::Error::Msg(text),
        ZoneError::Model(e) => e,
    }
}

/// What `scaleEach` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct EachResult {
    pub n: f64,
    pub loose: f64,
    pub plan: Vec<EachPlan>,
}
/// `scaleEach(model, path, sel, opts, label)`: resize each object once, in one undo step.
pub fn scale_each(model: &mut Model, path: &[f64], sel: &[Sel], opts: &EachOpts, label: &str) -> Result<EachResult, String> {
    let (objects, loose) = each_objects(model, path, sel);
    if objects.is_empty() {
        return Ok(EachResult { n: 0.0, loose, plan: vec![] });
    }
    let plan = scale_each_plan(&objects, opts)?;
    model.change(label, |m| apply_plan(m, path, &objects, &plan)).map_err(|e| format!("{e:?}"))?;
    Ok(EachResult { n: objects.len() as f64, loose, plan })
}
/// `scaleEachPreview(model, path, objects, opts)`: show it without keeping it ([`scale_each_commit`] keeps it,
/// `Model::abort` throws it away).
pub fn scale_each_preview(model: &mut Model, path: &[f64], objects: &[EachObject], opts: &EachOpts) -> Result<Vec<EachPlan>, String> {
    let plan = scale_each_plan(objects, opts)?;
    if !model.previewing() {
        model.begin();
    }
    let all: Vec<Sel> = objects.iter().flat_map(|o| o.sel.iter().cloned()).collect();
    let scope: Vec<String> = model.context(path).map(|c| zone_scope(model, &c.def, &all, &[])).unwrap_or_default();
    model.preview(Some(&scope), |m| apply_plan(m, path, objects, &plan)).map_err(|e| format!("{e:?}"))?;
    Ok(plan)
}
/// `scaleEachCommit(model, label)`.
pub fn scale_each_commit(model: &mut Model, label: &str) -> crate::Res<()> {
    model.commit(label)
}

/// `scaleSelection(model, path, sel, fs, anchor, label)`: the number of things scaled (0 = nothing selected); one
/// undo step. `Err` with the JS text for a factor that is not above 0.
pub fn scale_selection(model: &mut Model, path: &[f64], sel: &[Sel], fs: [f64; 3], anchor: P3, label: &str) -> Result<f64, String> {
    let todo: Vec<Sel> = sel.iter().filter(|s| s.t == "e" || s.t == "f" || s.t == "i").cloned().collect();
    if todo.is_empty() {
        return Ok(0.0);
    }
    if !fs.iter().all(|f| *f > 0.0 && f.is_finite()) {
        return Err("scale factors must be above 0".into());
    }
    let m4 = scale_matrix(anchor, fs);
    let Some(did) = model.context(path).map(|c| c.def) else { return Err("no open group".into()) };
    model.change(label, |m| scale_sel(m, &did, &todo, &m4).map_err(model_error)).map_err(|e| format!("{e:?}"))?;
    Ok(todo.len() as f64)
}
