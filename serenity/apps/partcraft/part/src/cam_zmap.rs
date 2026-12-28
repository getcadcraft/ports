//! cam-sim.js (0.17.0): `class Sim`: the stock simulation, a Z-map (heightfield) of the stock on a square grid, cut by every
//! toolpath segment swept with the tool's tip profile and compared with the part's own heightfield. Method and limits (3-axis, tool
//! axis vertical): each cell keeps one height (the top of the stock there), so undercuts are not represented.
//!
//! The part is given as a [`SimModel`] (its stock, its box and `heightAt`); [`Sim::grid`] hands the arithmetic of
//! [`crate::cam_sim::both_sides`] the grid it reads.

use crate::cam_offset as o;
use crate::cam_paths::{PathError, segments};
use crate::cam_sim::{Mesh, SimGrid};
use crate::cam_tools::{ToolProfile, profile};
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::rc::Rc;

const DZ: f64 = 0.01;

/// The stock of a [`SimModel`].
#[derive(Clone, Debug)]
pub struct SimStock {
    /// `"cylinder"` or anything else (a box).
    pub kind: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub c: [f64; 2],
    pub r: f64,
}

/// What `new Sim(model)` reads of a model: its stock, its box and the part's top height at a point.
pub struct SimModel {
    pub stock: SimStock,
    pub box_min: [f64; 3],
    pub box_max: [f64; 3],
    pub height_at: Box<dyn Fn(f64, f64) -> f64>,
}

/// The options of `new Sim(model, {cell, tolV, tolLat})`.
#[derive(Clone, Copy, Debug)]
pub struct SimOpts {
    pub cell: f64,
    pub tol_v: f64,
    pub tol_lat: Option<f64>,
}
impl Default for SimOpts {
    fn default() -> Self {
        SimOpts { cell: 0.0, tol_v: 0.02, tol_lat: None }
    }
}

/// The answer of [`Sim::run`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunResult {
    pub removed: f64,
    pub gouges: usize,
    pub at: Vec<[f64; 3]>,
    pub rapid_cuts: usize,
    /// None with a path with no moves.
    pub rapid_at: Option<Vec<[f64; 3]>>,
    pub deepest: Option<f64>,
}

/// The answer of [`Sim::report`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub remaining: f64,
    pub max_left: f64,
    pub gouges: usize,
    pub deepest: f64,
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
    pub tol_v: f64,
    pub tol_lat: f64,
    pub volume: f64,
}

/// A watcher of [`Sim::run`]: the segments it follows and the callback after each.
pub struct Watch<'a> {
    pub segs: &'a [Value],
    pub after: &'a mut dyn FnMut(&Value),
}

/// `class Sim`.
pub struct Sim {
    pub model: Rc<SimModel>,
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub top: f64,
    pub bottom: f64,
    pub z: Vec<f64>,
    pub in_stock: Vec<u8>,
    pub tol_v: f64,
    pub tol_lat: f64,
    hp: Option<Vec<f64>>,
    pub gouge: Vec<u8>,
    /// `lo`: the underside of a turned simulation.
    pub lo: Option<Vec<f64>>,
    allow: Option<Vec<f64>>,
    /// `log`: `{op, ...result}` of every run.
    pub log: Vec<(Value, RunResult)>,
}

fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn at(v: &[f64], k: usize) -> f64 {
    v.get(k).copied().unwrap_or(f64::NAN)
}
fn put(v: &mut [f64], k: usize, x: f64) {
    if let Some(s) = v.get_mut(k) {
        *s = x;
    }
}
fn idx_range(lo: f64, hi: f64, n: usize) -> (usize, usize, bool) {
    let a = js::max(0.0, lo.floor());
    let b = js::min(n as f64 - 1.0, hi.floor());
    (a as usize, b as usize, a <= b)
}

impl Sim {
    /// `new Sim(model, opts)`; the JS throws `cam.sim.grid_too_fine` for a grid over 4e6 cells.
    pub fn new(model: Rc<SimModel>, o: SimOpts) -> Result<Sim, String> {
        let s = &model.stock;
        let (w, h) = (s.max[0] - s.min[0], s.max[1] - s.min[1]);
        let cell = if o.cell > 0.0 { o.cell } else { js::min(2.0, js::max(0.1, js::max(w, h) / 500.0)) };
        let nx = js::max(1.0, (w / cell).ceil());
        let ny = js::max(1.0, (h / cell).ceil());
        if nx * ny > 4e6 {
            return Err(t("cam.sim.grid_too_fine", &[]));
        }
        let (nx, ny) = (nx as usize, ny as usize);
        let n = nx * ny;
        let (top, bottom) = (s.max[2], s.min[2]);
        let mut z = vec![0.0; n];
        let mut in_stock = vec![0u8; n];
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (s.min[0] + (i as f64 + 0.5) * cell, s.min[1] + (j as f64 + 0.5) * cell);
                let ins = if s.kind == "cylinder" { js::hypot2(x - s.c[0], y - s.c[1]) <= s.r } else { x <= s.max[0] && y <= s.max[1] };
                if let Some(c) = in_stock.get_mut(j * nx + i) {
                    *c = u8::from(ins);
                }
                put(&mut z, j * nx + i, if ins { top } else { f64::NEG_INFINITY });
            }
        }
        let diag =
            js::hypot3(model.box_max[0] - model.box_min[0], model.box_max[1] - model.box_min[1], model.box_max[2] - model.box_min[2]);
        let tol_lat = o.tol_lat.unwrap_or(2e-4 * diag + 0.01);
        let (x0, y0) = (s.min[0], s.min[1]);
        Ok(Sim {
            model: Rc::clone(&model),
            cell,
            nx,
            ny,
            x0,
            y0,
            top,
            bottom,
            z,
            in_stock,
            tol_v: o.tol_v,
            tol_lat,
            hp: None,
            gouge: vec![0; n],
            lo: None,
            allow: None,
            log: Vec::new(),
        })
    }

    /// `centre(i, j)`.
    pub fn centre(&self, i: usize, j: usize) -> [f64; 2] {
        [self.x0 + (i as f64 + 0.5) * self.cell, self.y0 + (j as f64 + 0.5) * self.cell]
    }

    /// `partHeights()`: the part's top at every cell centre (`-inf` where there is none).
    pub fn part_heights(&mut self) -> Vec<f64> {
        if let Some(h) = &self.hp {
            return h.clone();
        }
        let mut hp = vec![0.0; self.nx * self.ny];
        for j in 0..self.ny {
            for i in 0..self.nx {
                let c = self.centre(i, j);
                put(&mut hp, j * self.nx + i, (self.model.height_at)(c[0], c[1]));
            }
        }
        self.hp = Some(hp.clone());
        hp
    }

    fn hp_at(&mut self, k: usize) -> f64 {
        if self.hp.is_none() {
            self.part_heights();
        }
        self.hp.as_ref().map_or(f64::NAN, |h| at(h, k))
    }

    /// `erodedHeight(i, j)`: the part's height at a cell with the lateral tolerance (min over the centre and 8 points `tolLat` away).
    pub fn eroded_height(&mut self, i: usize, j: usize) -> f64 {
        let [x, y] = self.centre(i, j);
        let mut m = self.hp_at(j * self.nx + i);
        let mut k = 0;
        while k < 8 && m > f64::NEG_INFINITY {
            let a = (f64::from(k) * std::f64::consts::PI) / 4.0;
            m = js::min(m, (self.model.height_at)(x + self.tol_lat * js::cos(a), y + self.tol_lat * js::sin(a)));
            k += 1;
        }
        m
    }

    /// `maxIn(x, y, r)`: the highest stock within radius r of (x, y).
    pub fn max_in(&self, x: f64, y: f64, r: f64) -> f64 {
        let (i0, i1, oki) = idx_range((x - r - self.x0) / self.cell, (x + r - self.x0) / self.cell, self.nx);
        let (j0, j1, okj) = idx_range((y - r - self.y0) / self.cell, (y + r - self.y0) / self.cell, self.ny);
        let mut m = f64::NEG_INFINITY;
        if oki && okj {
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let c = self.centre(i, j);
                    if js::hypot2(c[0] - x, c[1] - y) <= r + self.cell * 0.71 {
                        m = js::max(m, at(&self.z, j * self.nx + i));
                    }
                }
            }
        }
        m
    }

    /// `stamp(prim, z, prof)`: lower the cells under one flat XY track (a prim) at height z; the cells lowered by more than tolV.
    pub fn stamp(&mut self, prim: &Value, z: f64, prof: &ToolProfile) -> usize {
        let r = prof.r;
        let b = o::box_of(prim);
        let (i0, i1, oki) = idx_range((b[0] - r - self.x0) / self.cell, (b[2] + r - self.x0) / self.cell, self.nx);
        let (j0, j1, okj) = idx_range((b[1] - r - self.y0) / self.cell, (b[3] + r - self.y0) / self.cell, self.ny);
        let mut hit = 0;
        if !(oki && okj) {
            return 0;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                let k = j * self.nx + i;
                if self.in_stock.get(k).copied().unwrap_or(0) == 0 {
                    continue;
                }
                let zc = z + prof.h(o::dist_to_prim(self.centre(i, j), prim));
                if zc < at(&self.z, k) {
                    let floor = self.lo.as_ref().map_or(zc, |lo| js::max(zc, at(lo, k)));
                    if at(&self.z, k) - floor > self.tol_v {
                        hit += 1;
                    }
                    put(&mut self.z, k, zc);
                }
            }
        }
        hit
    }

    /// `sweep(s, prof)`: sweep one segment (`{k, a, b, c?, sw?}`); the cells lowered by more than tolV.
    pub fn sweep(&mut self, s: &Value, prof: &ToolProfile) -> usize {
        let (a, b) = (p3(s.get("a")), p3(s.get("b")));
        let is_arc = jv::s(s, "k") == "arc";
        let (c, sw) = (p3(s.get("c")), jv::as_num(s.get("sw")).unwrap_or(f64::NAN));
        let dz = b[2] - a[2];
        let flat = dz.abs() < 1e-9;
        let xy_len = if is_arc { sw.abs() * js::hypot2(a[0] - c[0], a[1] - c[1]) } else { js::hypot2(b[0] - a[0], b[1] - a[1]) };
        let prim_of = |t0: f64, t1: f64| -> Value {
            if is_arc {
                let r = js::hypot2(a[0] - c[0], a[1] - c[1]);
                let a0 = js::atan2(a[1] - c[1], a[0] - c[0]);
                return o::arc([c[0], c[1]], r, a0 + sw * t0, sw * (t1 - t0), None, None);
            }
            let p = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            o::line(p(t0), p(t1))
        };
        if flat {
            return self.stamp(&prim_of(0.0, 1.0), a[2], prof);
        }
        if xy_len < 1e-9 {
            return self.stamp(&o::line([a[0], a[1]], [a[0], a[1]]), js::min(a[2], b[2]), prof);
        }
        let n = js::max(1.0, (dz.abs() / DZ).ceil());
        let mut hit = 0;
        let mut i = 0.0;
        while i < n {
            hit += self.stamp(&prim_of(i / n, (i + 1.0) / n), js::min(a[2] + (dz * i) / n, a[2] + (dz * (i + 1.0)) / n), prof);
            i += 1.0;
        }
        hit
    }

    /// `run(path, start, watch)`: cut one operation's path.
    pub fn run(&mut self, path: &Value, start: Option<&Value>, mut watch: Option<Watch>) -> Result<RunResult, PathError> {
        if jv::arr(path.get("moves")).is_empty() {
            return Ok(RunResult::default());
        }
        let prof = profile(path.get("tool").unwrap_or(&Value::Null));
        let before = self.volume();
        let mut rapid_cuts = 0;
        let mut rapid_at: Vec<[f64; 3]> = Vec::new();
        let segs = segments(std::slice::from_ref(path), start)?;
        let engrave = path.get("info").and_then(|i| jv::as_num(i.get("engraveDepth")));
        let engraving = engrave.is_some_and(|e| e > 0.0);
        let breaks = path.get("breaks").filter(|b| jv::truthy(Some(b)));
        let was = if engraving || breaks.is_some() { Some(self.z.clone()) } else { None };
        let lead = watch.as_ref().map_or(0, |w| w.segs.len().saturating_sub(segs.len()));
        if let Some(w) = watch.as_mut() {
            for i in 0..lead {
                if let Some(s) = w.segs.get(i) {
                    (w.after)(s);
                }
            }
        }
        for (i, s) in segs.iter().enumerate() {
            let hit = self.sweep(s, &prof);
            if jv::s(s, "k") == "rapid" && hit > 0 {
                rapid_cuts += 1;
                if rapid_at.len() < 20 {
                    rapid_at.push(p3(s.get("b")));
                }
            }
            if let Some(w) = watch.as_mut() {
                if let Some(s) = w.segs.get(i + lead) {
                    (w.after)(s);
                }
            }
        }
        if let (Some(was), true) = (&was, engraving) {
            self.allow_engraved(was, engrave.unwrap_or(0.0));
        }
        if let (Some(was), Some(zones)) = (&was, breaks) {
            self.allow_breaks(was, jv::arr(Some(zones)));
        }
        let g = self.find_gouges();
        let res =
            RunResult { removed: before - self.volume(), gouges: g.0, at: g.1, rapid_cuts, rapid_at: Some(rapid_at), deepest: Some(g.2) };
        self.log.push((path.get("op").and_then(|o| o.get("id")).cloned().unwrap_or(Value::Null), res.clone()));
        Ok(res)
    }

    /// `volume()`: the stock volume (above the stock bottom).
    pub fn volume(&self) -> f64 {
        let mut v = 0.0;
        for k in 0..self.z.len() {
            let f = self.lo.as_ref().map_or(self.bottom, |lo| at(lo, k));
            if self.in_stock.get(k).copied().unwrap_or(0) != 0 && at(&self.z, k) > f {
                v += at(&self.z, k) - f;
            }
        }
        v * self.cell * self.cell
    }

    fn allow_vec(&mut self) -> &mut Vec<f64> {
        let n = self.z.len();
        self.allow.get_or_insert_with(|| vec![f64::INFINITY; n])
    }

    /// `allowEngraved(was, depth)` (0.16 MW.1777): an engraving goes into the face on purpose.
    pub fn allow_engraved(&mut self, was: &[f64], depth: f64) {
        let hp = self.part_heights();
        self.allow_vec();
        for j in 0..self.ny {
            for i in 0..self.nx {
                let k = j * self.nx + i;
                if at(&self.z, k) < at(was, k)
                    && at(&hp, k) > f64::NEG_INFINITY
                    && self.eroded_height(i, j) - at(&self.z, k) <= depth + self.tol_v
                {
                    let zk = at(&self.z, k);
                    if let Some(a) = self.allow.as_mut() {
                        put(a, k, zk);
                    }
                }
            }
        }
    }

    /// `allowBreaks(was, zones)` (0.16 MW.1783): an edge break cuts the part on purpose; `zones` = `[{a, b, L, depth}]`.
    pub fn allow_breaks(&mut self, was: &[f64], zones: &[Value]) {
        self.allow_vec();
        let hp = self.part_heights();
        for q in zones {
            let (qa, qb) = (p3(q.get("a")), p3(q.get("b")));
            let (l, depth) = (jv::as_num(q.get("L")).unwrap_or(f64::NAN), jv::as_num(q.get("depth")).unwrap_or(f64::NAN));
            let r = l + self.cell + self.tol_lat;
            let (i0, i1, oki) =
                idx_range((js::min(qa[0], qb[0]) - r - self.x0) / self.cell, (js::max(qa[0], qb[0]) + r - self.x0) / self.cell, self.nx);
            let (j0, j1, okj) =
                idx_range((js::min(qa[1], qb[1]) - r - self.y0) / self.cell, (js::max(qa[1], qb[1]) + r - self.y0) / self.cell, self.ny);
            if !(oki && okj) {
                continue;
            }
            let (dx, dy) = (qb[0] - qa[0], qb[1] - qa[1]);
            let l2 = dx * dx + dy * dy;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = j * self.nx + i;
                    if !(at(&self.z, k) < at(was, k)) || !(at(&hp, k) > f64::NEG_INFINITY) {
                        continue;
                    }
                    let [x, y] = self.centre(i, j);
                    let u = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((x - qa[0]) * dx + (y - qa[1]) * dy) / l2)) } else { 0.0 };
                    if js::hypot2(x - qa[0] - dx * u, y - qa[1] - dy * u) > r {
                        continue;
                    }
                    if self.eroded_height(i, j) - at(&self.z, k) <= depth + self.tol_v + 0.02 {
                        let zk = at(&self.z, k);
                        if let Some(a) = self.allow.as_mut() {
                            let cur = at(a, k);
                            put(a, k, js::min(cur, zk));
                        }
                    }
                }
            }
        }
    }

    /// `findGouges()`: mark new gouge cells; the count, up to 50 spots `[x, y, depth]` and the deepest.
    pub fn find_gouges(&mut self) -> (usize, Vec<[f64; 3]>, f64) {
        let hp = self.part_heights();
        let (mut count, mut deepest) = (0, 0.0);
        let mut spots = Vec::new();
        for j in 0..self.ny {
            for i in 0..self.nx {
                let k = j * self.nx + i;
                let zk = at(&self.z, k);
                if self.gouge.get(k).copied().unwrap_or(1) != 0 || !(at(&hp, k) > f64::NEG_INFINITY) || zk >= at(&hp, k) - self.tol_v {
                    continue;
                }
                if self.allow.as_ref().is_some_and(|a| zk >= at(a, k) - self.tol_v) {
                    continue;
                }
                let he = self.eroded_height(i, j);
                if !(zk < he - self.tol_v) {
                    continue;
                }
                if let Some(g) = self.gouge.get_mut(k) {
                    *g = 1;
                }
                count += 1;
                deepest = js::max(deepest, he - zk);
                if spots.len() < 50 {
                    let c = self.centre(i, j);
                    spots.push([c[0], c[1], he - zk]);
                }
            }
        }
        (count, spots, deepest)
    }

    /// `report()`: remaining stock above the part, deepest gouge, cells, method.
    pub fn report(&mut self) -> Report {
        let hp = self.part_heights();
        let (mut remaining, mut max_left, mut gouges, mut deepest) = (0.0, 0.0, 0, 0.0);
        for j in 0..self.ny {
            for i in 0..self.nx {
                let k = j * self.nx + i;
                if self.in_stock.get(k).copied().unwrap_or(0) == 0 {
                    continue;
                }
                let floor = if at(&hp, k) > f64::NEG_INFINITY { js::max(at(&hp, k), self.bottom) } else { self.bottom };
                let left = at(&self.z, k) - floor;
                if left > self.tol_v {
                    remaining += left;
                    max_left = js::max(max_left, left);
                }
                if self.gouge.get(k).copied().unwrap_or(0) != 0 {
                    gouges += 1;
                    deepest = js::max(deepest, self.eroded_height(i, j) - at(&self.z, k));
                }
            }
        }
        let a = self.cell * self.cell;
        Report {
            remaining: remaining * a,
            max_left,
            gouges,
            deepest,
            cell: self.cell,
            nx: self.nx,
            ny: self.ny,
            tol_v: self.tol_v,
            tol_lat: self.tol_lat,
            volume: self.volume(),
        }
    }

    /// `turnedSim(model, about)` (0.14 MW.476): the stock this side left, turned 180 degrees about the line through the stock's
    /// middle along `about` (`"x"` | `"y"`), as the stock of the other side.
    pub fn turned_sim(&self, model: Rc<SimModel>, about: &str) -> Result<Sim, String> {
        let mut b = Sim::new(model, SimOpts { cell: self.cell, tol_v: self.tol_v, tol_lat: None })?;
        let s = &self.model.stock;
        if about == "x" {
            b.y0 = s.min[1] + s.max[1] - (self.y0 + self.ny as f64 * self.cell);
        } else {
            b.x0 = s.min[0] + s.max[0] - (self.x0 + self.nx as f64 * self.cell);
        }
        b.cell = self.cell;
        b.hp = None;
        let mut lo = vec![0.0; b.nx * b.ny];
        for j in 0..b.ny {
            for i in 0..b.nx {
                let k = j * b.nx + i;
                let m = crate::cam_sim::mirror_cell(self.nx, self.ny, i, j, about);
                let ins = self.in_stock.get(m).copied().unwrap_or(0);
                if let Some(c) = b.in_stock.get_mut(k) {
                    *c = ins;
                }
                put(
                    &mut lo,
                    k,
                    if ins != 0 { js::min(self.top, self.top + self.bottom - js::max(at(&self.z, m), self.bottom)) } else { self.top },
                );
                put(&mut b.z, k, if ins != 0 { self.top } else { f64::NEG_INFINITY });
            }
        }
        b.lo = Some(lo);
        Ok(b)
    }

    /// `at(x, y)`: the height of the stock at (x, y) (nearest cell).
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let i = ((x - self.x0) / self.cell).floor();
        let j = ((y - self.y0) / self.cell).floor();
        if i < 0.0 || j < 0.0 || i >= self.nx as f64 || j >= self.ny as f64 {
            return f64::NEG_INFINITY;
        }
        at(&self.z, j as usize * self.nx + i as usize)
    }

    /// `deviation()`: stock against the model at every cell (`> 0` stock left, `< 0` cut into the model; NaN outside the stock).
    pub fn deviation(&mut self) -> Vec<f32> {
        let hp = self.part_heights();
        (0..self.nx * self.ny)
            .map(|k| {
                if self.in_stock.get(k).copied().unwrap_or(0) == 0 {
                    return f32::NAN;
                }
                let floor = if at(&hp, k) > f64::NEG_INFINITY { js::max(at(&hp, k), self.bottom) } else { self.bottom };
                (at(&self.z, k) - floor) as f32
            })
            .collect()
    }

    /// `colorAt(dev, scale)`.
    pub fn color_at(&mut self, dev: f64, scale: f64) -> [f64; 3] {
        self.grid().color_at(dev, scale)
    }

    /// The grid [`crate::cam_sim::both_sides`] reads.
    pub fn grid(&mut self) -> SimGrid {
        let ph = self.part_heights();
        SimGrid {
            nx: self.nx,
            ny: self.ny,
            x0: self.x0,
            y0: self.y0,
            cell: self.cell,
            top: self.top,
            bottom: self.bottom,
            tol_v: self.tol_v,
            z: self.z.clone(),
            in_stock: self.in_stock.clone(),
            part_heights: ph,
        }
    }

    /// `toMesh(step, {colors, scale})`: the Z-map as a triangle mesh (work coordinates).
    pub fn to_mesh(&mut self, step: usize, colors: bool, scale: f64) -> Mesh {
        let step = step.max(1);
        let (nx, ny) = (self.nx.div_ceil(step) + 1, self.ny.div_ceil(step) + 1);
        let mut pos = vec![0f32; nx * ny * 3];
        let mut idx: Vec<u32> = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let (ci, cj) = ((self.nx - 1).min(i * step), (self.ny - 1).min(j * step));
                let k = (j * nx + i) * 3;
                let zz = at(&self.z, cj * self.nx + ci);
                let set = |pos: &mut Vec<f32>, o: usize, v: f64| {
                    if let Some(s) = pos.get_mut(k + o) {
                        *s = v as f32;
                    }
                };
                set(&mut pos, 0, self.x0 + self.nx.min(i * step) as f64 * self.cell);
                set(&mut pos, 1, self.y0 + self.ny.min(j * step) as f64 * self.cell);
                set(&mut pos, 2, if zz > f64::NEG_INFINITY { js::max(zz, self.bottom) } else { self.bottom });
            }
        }
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let (a, b) = (j * nx + i, j * nx + i + 1);
                let (c, d) = (a + nx, a + nx + 1);
                if self.in_stock.get((self.ny - 1).min(j * step) * self.nx + (self.nx - 1).min(i * step)).copied().unwrap_or(0) != 0 {
                    idx.extend([a, b, d, a, d, c].map(|v| v as u32));
                }
            }
        }
        let mut col = None;
        if colors {
            let dev = self.deviation();
            let mut cv = vec![0f32; nx * ny * 3];
            for j in 0..ny {
                for i in 0..nx {
                    let (ci, cj) = ((self.nx - 1).min(i * step), (self.ny - 1).min(j * step));
                    let c = self.color_at(f64::from(dev.get(cj * self.nx + ci).copied().unwrap_or(f32::NAN)), scale);
                    let k = (j * nx + i) * 3;
                    for (o, v) in c.iter().enumerate() {
                        if let Some(s) = cv.get_mut(k + o) {
                            *s = *v as f32;
                        }
                    }
                }
            }
            col = Some(cv);
        }
        Mesh { positions: pos, indices: idx, colors: col }
    }
}
