//! cam-waterline.js (0.17.0): the operation `opWaterline` and the helpers that write its moves (`leadArc`, `startOf`, `enter`,
//! `feedPoint`, `cutWall`, `rampTurn`, `cutOpen`), on the operation context, the path recorder and the mesh [`Dropper`].

use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_dropper::{DropOpts, Dropper};
use crate::cam_finish::{CutDropper, FinishHeights};
use crate::cam_finish_ops::finish_heights_of;
use crate::cam_offset as o;
use crate::cam_paths::Path;
use crate::cam_waterline::{
    ArcParam, Outline, RLoop, arc_param, area_sign, cut_heights, eps_of, level_outlines, outline_grid, relate, steep_pieces, thin,
};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

const DEG: f64 = std::f64::consts::PI / 180.0;
type P2 = [f64; 2];
type R = Result<(), String>;

fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}

/// One loop of one height and where it goes on.
struct WLoop {
    pts: Vec<P2>,
    closed: bool,
    sense: f64,
    z: f64,
    parents: Vec<usize>,
    child: Option<usize>,
    ramp: bool,
    continues: bool,
    wall: usize,
}

struct Job<'a> {
    dr: &'a Dropper,
    ctx: &'a Ctx,
    pa: &'a mut Path,
    h: FinishHeights,
    eps: f64,
    grid_c: f64,
    lead: f64,
    deep: bool,
    climb: bool,
    feed: f64,
    plunge: f64,
    tool_d: f64,
    tol: f64,
}

/// `airNormal(d, climb)`.
fn air_normal(d: P2, climb: bool) -> P2 {
    if climb { [-d[1], d[0]] } else { [d[1], -d[0]] }
}
/// `unit(a, b)`.
fn unit(a: P2, b: P2) -> P2 {
    let l0 = js::hypot2(b[0] - a[0], b[1] - a[1]);
    let l = if l0 == 0.0 { 1.0 } else { l0 };
    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
}
fn pt(v: &[P2], k: usize) -> P2 {
    v.get(k).copied().unwrap_or([f64::NAN, f64::NAN])
}

impl Job<'_> {
    /// `leadArc(job, at, d, z, out)`: the quarter arc onto (or off) a point going in direction d, on the air side.
    fn lead_arc(&self, at: P2, d: P2, z: f64, out: bool) -> Option<Value> {
        let n = air_normal(d, self.climb);
        let side = js::sign(d[0] * n[1] - d[1] * n[0]);
        let mut r = self.lead;
        while r >= 0.05 {
            let c = [at[0] + n[0] * r, at[1] + n[1] * r];
            let a0 = if out { js::atan2(-n[1], -n[0]) } else { js::atan2(-d[1], -d[0]) };
            let arc = o::arc(c, r, a0, (side * std::f64::consts::PI) / 2.0, None, None);
            let mut clear = true;
            let mut k = 0;
            while clear && k <= 8 {
                let q = o::point_at(&arc, k as f64 / 8.0);
                clear = !(self.dr.tip(q[0], q[1]) > z + self.eps);
                k += 1;
            }
            if clear {
                return Some(arc);
            }
            r /= 2.0;
        }
        None
    }

    /// `startOf(job, loop, z)`: where to start a closed loop: the nearest of a dozen places with room for the lead arc.
    fn start_of(&self, pts: &[P2], z: f64) -> (usize, Option<Value>) {
        let n = pts.len();
        let len = |i: usize| js::hypot2(pt(pts, (i + 1) % n)[0] - pts[i][0], pt(pts, (i + 1) % n)[1] - pts[i][1]);
        let near = |i: usize| match self.pa.pos {
            Some(p) => js::hypot2(pts[i][0] - p[0], pts[i][1] - p[1]),
            None => 0.0,
        };
        let cmp = |a: f64, b: f64| a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal);
        let idx: Vec<usize> = (0..n).collect();
        let mut by_len = idx.clone();
        by_len.sort_by(|a, b| cmp(len(*b), len(*a)));
        by_len.truncate(6);
        let step = js::max(1.0, ((n as f64) / 12.0).floor()) as usize;
        let mut cand: Vec<usize> = Vec::new();
        for i in by_len.into_iter().chain(idx.into_iter().filter(|i| i % step == 0)) {
            if !cand.contains(&i) {
                cand.push(i);
            }
        }
        cand.sort_by(|a, b| cmp(near(*a), near(*b)));
        let first = cand.first().copied().unwrap_or(0);
        if !(self.lead > 0.0) {
            return (first, None);
        }
        for &i in &cand {
            if let Some(arc) = self.lead_arc(pts[i], unit(pts[i], pt(pts, (i + 1) % n)), z, false) {
                return (i, Some(arc));
            }
        }
        (first, None)
    }

    /// `enter(job, at, arc, z)`: lift, go over and come down at the start of the lead (or of the run).
    fn enter(&mut self, at: P2, arc: Option<&Value>, z: f64) {
        let s = match arc {
            Some(a) => o::point_at(a, 0.0),
            None => at,
        };
        if self.pa.pos.is_some() {
            self.pa.rapid_z(self.h.retract);
            self.pa.rapid(s[0], s[1], self.h.retract);
        } else {
            self.pa.rapid(s[0], s[1], self.h.clearance);
            self.pa.rapid_z(self.h.retract);
        }
        self.pa.feed(s[0], s[1], z, self.plunge);
        if let Some(a) = arc {
            self.pa.prim(a, z, z, self.feed);
        }
    }

    /// `feedPoint(job, x, y, z)`.
    fn feed_point(&mut self, x: f64, y: f64, z: f64) {
        self.pa.feed(x, y, z, self.feed);
        if !self.deep && self.ctx.stock_at(x, y, self.tool_d / 4.0) - z > self.tool_d * 0.5 {
            self.deep = true;
        }
    }

    /// `rampTurn(job, a, b, z0, z1)`: one turn from the loop at z0 to the loop at z1.
    fn ramp_turn(&mut self, a: &ArcParam, b: &ArcParam, z0: f64, z1: f64) {
        let len = js::max(8.0, (js::max(a.length, b.length) / self.grid_c).ceil());
        let mut all: Vec<f64> = a.shares.iter().chain(b.shares.iter()).copied().collect();
        let mut k = 0.0;
        while k < len {
            all.push((k + 1.0) / len);
            k += 1.0;
        }
        all.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let at = |u: f64| {
            let (pa, pb) = (a.point(u), b.point(u));
            [pa[0] + (pb[0] - pa[0]) * u, pa[1] + (pb[1] - pa[1]) * u]
        };
        let mut last = 0.0;
        for u in all {
            if u - last < 1e-9 && u < 1.0 {
                continue;
            }
            let mut q = at(u);
            let z = z0 + (z1 - z0) * u;
            let mut tip = self.dr.tip(q[0], q[1]);
            if tip > z + self.eps {
                let n = air_normal(unit(at(js::max(0.0, u - 1e-3)), at(js::min(1.0, u + 1e-3))), self.climb);
                for s in [self.tol / 2.0, self.tol, 2.0 * self.tol] {
                    let r = [q[0] + n[0] * s, q[1] + n[1] * s];
                    let h = self.dr.tip(r[0], r[1]);
                    if h <= z + self.eps {
                        q = r;
                        tip = h;
                        break;
                    }
                }
            }
            self.feed_point(q[0], q[1], js::max(z, tip));
            last = u;
        }
    }

    /// `cutOpen(job, loop)`.
    fn cut_open(&mut self, pts: &[P2], z: f64) {
        let on = if self.lead > 0.0 { self.lead_arc(pts[0], unit(pts[0], pt(pts, 1)), z, false) } else { None };
        self.enter(pts[0], on.as_ref(), z);
        for q in &pts[1..] {
            self.feed_point(q[0], q[1], z);
        }
        let n = pts.len();
        let e = pts[n - 1];
        let off = if self.lead > 0.0 { self.lead_arc(e, unit(pt(pts, n.wrapping_sub(2)), e), z, true) } else { None };
        if let Some(a) = off {
            self.pa.prim(&a, z, z, self.feed);
        }
    }

    /// `cutWall(job, loops)`.
    fn cut_wall(&mut self, arena: &[WLoop], loops: &[usize]) {
        let mut k = 0;
        while k < loops.len() {
            let first = &arena[loops[k]];
            if !first.closed {
                self.cut_open(&first.pts, first.z);
                k += 1;
                continue;
            }
            let (mut i, arc) = self.start_of(&first.pts, first.z);
            let pts = &first.pts;
            let n = pts.len();
            self.enter(pts[i], arc.as_ref(), first.z);
            for j in 1..=n {
                let q = pts[(i + j) % n];
                self.feed_point(q[0], q[1], first.z);
            }
            let mut lp = first;
            while lp.ramp {
                let Some(ci) = lp.child else { break };
                let nx = &arena[ci];
                let a = arc_param(&lp.pts, true, i);
                let here = lp.pts[i];
                let (mut j, mut d) = (0usize, f64::INFINITY);
                for (m, q) in nx.pts.iter().enumerate() {
                    let e = js::hypot2(q[0] - here[0], q[1] - here[1]);
                    if e < d {
                        d = e;
                        j = m;
                    }
                }
                let b = arc_param(&nx.pts, true, j);
                self.ramp_turn(&a, &b, lp.z, nx.z);
                lp = nx;
                i = j;
                k += 1;
            }
            if !std::ptr::eq(lp, first) {
                let m = lp.pts.len();
                for j in 1..=m {
                    let q = lp.pts[(i + j) % m];
                    self.feed_point(q[0], q[1], lp.z);
                }
            }
            let at = lp.pts[i];
            let off = if self.lead > 0.0 { self.lead_arc(at, unit(at, pt(&lp.pts, (i + 1) % lp.pts.len())), lp.z, true) } else { None };
            if let Some(a) = off {
                self.pa.prim(&a, lp.z, lp.z, self.feed);
            }
            k += 1;
        }
    }
}

struct Wall {
    loops: Vec<usize>,
    done: bool,
}

/// `opWaterline(op, ctx, P)`: steep walls at constant heights.
pub fn op_waterline(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let tol = pn(&p, "tolerance");
    let eps = eps_of(tol);
    let h = finish_heights_of(op, ctx);
    let leave = pn(&p, "leave");
    let dr = Dropper::new(&model, &tool, &DropOpts { leave, whole: true, ..DropOpts::default() })?;
    let top = match p.get("top") {
        Some(v) if !v.is_null() => jv::n(&p, "top"),
        _ => model.box_max[2] + leave,
    };
    let bottom = if matches!(p.get("bottom"), Some(Value::Null)) { model.box_min[2] } else { pn(&p, "bottom") };
    let heights = if top > bottom + 1e-9 {
        cut_heights(&model.mesh.positions, &model.mesh.indices, top, bottom, pn(&p, "stepdown"), leave)
    } else {
        Vec::new()
    };
    if heights.is_empty() {
        ctx.warn(t("mfg.waterline.nothing", &[]), None);
        return Ok(());
    }
    let grid = outline_grid(&dr, model.box_min, model.box_max, None);
    let climb = jv::truthy(p.get("climb"));
    let slope_limit = pn(&p, "slopeLimit");
    let mut arena: Vec<WLoop> = Vec::new();
    let mut levels: Vec<Vec<usize>> = Vec::new();
    for &z in &heights {
        let mut ids = Vec::new();
        for l in level_outlines(&dr, &grid, z, tol) {
            for q in steep_pieces(&dr, &l, slope_limit, tol, grid.c) {
                let Outline { pts, closed } = q;
                let mut pts = thin(&pts, closed, tol / 4.0);
                if climb {
                    pts.reverse();
                }
                if pts.len() >= if closed { 3 } else { 2 } {
                    let sense = if closed { area_sign(&pts) } else { 0.0 };
                    arena.push(WLoop {
                        pts,
                        closed,
                        sense,
                        z,
                        parents: Vec::new(),
                        child: None,
                        ramp: false,
                        continues: false,
                        wall: usize::MAX,
                    });
                    ids.push(arena.len() - 1);
                }
            }
        }
        levels.push(ids);
    }
    let reach = js::max(2.0 * grid.c, js::min(4.0 * dr.r, pn(&p, "stepdown") / js::tan(js::max(20.0, slope_limit) * DEG) + 2.0 * grid.c));
    let mut fallbacks = 0usize;
    let ramp_between = jv::s(&p, "between") == "ramp";
    for k in 0..levels.len().saturating_sub(1) {
        let rl = |ids: &[usize]| -> Vec<RLoop> {
            ids.iter().map(|&i| RLoop { pts: arena[i].pts.clone(), closed: arena[i].closed, sense: arena[i].sense }).collect()
        };
        let groups = relate(&rl(&levels[k]), &rl(&levels[k + 1]), reach);
        for g in groups {
            let ups: Vec<usize> = g.up.iter().map(|&i| levels[k][i]).collect();
            let downs: Vec<usize> = g.down.iter().map(|&j| levels[k + 1][j]).collect();
            let single = ups.len() == 1 && downs.len() == 1;
            if single {
                arena[ups[0]].child = Some(downs[0]);
                arena[downs[0]].continues = true;
            }
            for &d in &downs {
                arena[d].parents.extend(ups.iter().copied());
            }
            let ramp = ramp_between && single && arena[ups[0]].closed && arena[downs[0]].closed;
            if ramp {
                arena[ups[0]].ramp = true;
            } else if ramp_between {
                fallbacks += 1;
            }
        }
    }
    let mut walls: Vec<Wall> = Vec::new();
    for ids in &levels {
        for &l in ids {
            if arena[l].continues {
                continue;
            }
            let wi = walls.len();
            let mut loops = Vec::new();
            let mut q = Some(l);
            while let Some(c) = q {
                arena[c].wall = wi;
                loops.push(c);
                q = arena[c].child;
            }
            walls.push(Wall { loops, done: false });
        }
    }
    if walls.is_empty() {
        ctx.warn(t("mfg.waterline.nothing", &[]), None);
        return Ok(());
    }
    let n_walls = walls.len();
    let n_loops: usize = levels.iter().map(Vec::len).sum();
    let (deep, fall_msg) = {
        let c: &Ctx = ctx;
        let mut job = Job {
            dr: &dr,
            ctx: c,
            pa,
            h,
            eps,
            grid_c: grid.c,
            lead: pn(&p, "lead") * pn(&tool, "d"),
            deep: false,
            climb,
            feed: pn(&sp, "feed"),
            plunge: pn(&sp, "plunge"),
            tool_d: pn(&tool, "d"),
            tol,
        };
        let mut cut = 0;
        while cut < n_walls {
            let mut best: Option<usize> = None;
            let mut bd = f64::INFINITY;
            for (wi, w) in walls.iter().enumerate() {
                if w.done {
                    continue;
                }
                let ready = w
                    .loops
                    .iter()
                    .all(|&l| arena[l].parents.iter().all(|&q| arena[q].wall == wi || walls.get(arena[q].wall).is_some_and(|x| x.done)));
                if !ready {
                    continue;
                }
                let l0 = &arena[w.loops[0]];
                let d = match job.pa.pos {
                    Some(pp) => l0.pts.iter().fold(f64::INFINITY, |m, q| js::min(m, js::hypot2(q[0] - pp[0], q[1] - pp[1]))) - 1e-6 * l0.z,
                    None => -l0.z,
                };
                if d < bd {
                    bd = d;
                    best = Some(wi);
                }
            }
            let Some(b) = best.or_else(|| walls.iter().position(|w| !w.done)) else { break };
            let loops = walls[b].loops.clone();
            job.cut_wall(&arena, &loops);
            walls[b].done = true;
            cut += 1;
        }
        if job.pa.pos.is_some() {
            let cl = job.h.clearance;
            job.pa.rapid_z(cl);
        }
        (job.deep, if fallbacks > 0 { Some(t("mfg.waterline.fallback", &[("n", F::N(fallbacks as f64))])) } else { None })
    };
    if deep {
        ctx.warn(t("mfg.finish.rough_first", &[]), None);
    }
    if let Some(m) = fall_msg {
        ctx.warn(m, None);
    }
    ctx.info_set("levels", jv::unum(heights.len()));
    ctx.info_set("walls", jv::unum(n_walls));
    ctx.info_set("loops", jv::unum(n_loops));
    ctx.info_set("fallbacks", jv::unum(fallbacks));
    Ok(())
}

/// The waterline operation.
pub fn waterline_ops() -> Vec<(&'static str, OpFn)> {
    vec![("waterline", op_waterline)]
}
