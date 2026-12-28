//! cam-rough3d.js (0.17.0): the operations `opRough3d` and `opRest3d` (`rough`), on the operation context, the path recorder and
//! the [`RoughGrid`] of [`crate::cam_rough3d`]. Straight rows with the outline of the allowed area, or (clearing `even`) the
//! curved passes of an even tool load worked in from the open sides of the stock.

use crate::cam_adaptive::{RegionRaster, region_passes};
use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_offset as o;
use crate::cam_paths::Path;
use crate::cam_rough3d::{GridOpts, GridStock, RoughGrid, distance2, levels_of, opened, simplify2};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

type P2 = [f64; 2];
type R = Result<(), String>;

fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn opt_num(v: &Value, k: &str) -> Option<f64> {
    match v.get(k) {
        Some(x) if !x.is_null() => jv::as_num(Some(x)),
        _ => None,
    }
}
fn path_length(pts: &[P2]) -> f64 {
    let mut l = 0.0;
    for k in 1..pts.len() {
        l += js::hypot2(pts[k][0] - pts[k - 1][0], pts[k][1] - pts[k - 1][1]);
    }
    l
}
/// `headOf(pts, len)`: the first `len` of a polyline.
fn head_of(pts: &[P2], len: f64) -> Vec<P2> {
    let mut out = vec![pts[0]];
    let mut left = len;
    let mut k = 1;
    while k < pts.len() && left > 1e-9 {
        let (a, b) = (pts[k - 1], pts[k]);
        let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
        if l <= left {
            out.push(b);
            left -= l;
        } else {
            out.push([a[0] + ((b[0] - a[0]) * left) / l, a[1] + ((b[1] - a[1]) * left) / l]);
            left = 0.0;
        }
        k += 1;
    }
    out
}

struct Rough<'a> {
    g: RoughGrid,
    pa: &'a mut Path,
    p: Value,
    tool_d: f64,
    r: f64,
    feed: f64,
    plunge: f64,
    ramp: f64,
    clearance: f64,
    retract: f64,
    even: bool,
    keep: f64,
    ns: i64,
    pad: i64,
    gap: i64,
    tan_a: f64,
    ramp_span: f64,
    link_max: f64,
    min_stock: f64,
    even_w: f64,
    bite_free: f64,
    plunges: usize,
    ramps: usize,
    cut_len: f64,
    passes: usize,
    flip: bool,
    narrow: usize,
    unreached: usize,
}

impl Rough<'_> {
    fn feed_height(&self) -> f64 {
        pn(&self.p, "feedHeight")
    }

    /// `enter(pts, z)`: come down to z at the start of a pass; the tool is somewhere above, or nowhere yet.
    fn enter(&mut self, pts: &[P2], z: f64) -> R {
        let s = pts[0];
        let (i, j) = (self.g.ix(s[0]), self.g.iy(s[1]));
        if self.pa.pos.is_none() {
            self.pa.rapid(s[0], s[1], self.clearance);
        } else {
            self.pa.rapid_z(self.retract);
            self.pa.rapid(s[0], s[1], self.retract);
        }
        let touch = self.g.touch(i, j);
        if !(touch > z + 1e-9) {
            self.pa.rapid_z(js::min(self.retract, z + self.feed_height()));
            self.pa.feed_z(z, self.plunge)?;
            return Ok(());
        }
        self.pa.rapid_z(js::min(self.retract, touch + self.feed_height()));
        let head = head_of(pts, self.ramp_span);
        let l = path_length(&head);
        let pz = self.pa.pos.map_or(f64::NAN, |p| p[2]);
        let z_from = js::min(touch, pz);
        if l < 0.5 * self.tool_d {
            self.pa.feed_z(z, self.plunge)?;
            self.plunges += 1;
            return Ok(());
        }
        self.pa.feed_z(z_from, self.plunge)?;
        let legs = js::max(1.0, ((z_from - z) / (l * self.tan_a) - 1e-9).ceil());
        if !(legs < 1e7) {
            return Err("Invalid array length".to_string());
        }
        let back: Vec<P2> = head.iter().rev().copied().collect();
        let mut k = 0.0;
        while k < legs {
            let leg = if (k as i64) % 2 != 0 { &back } else { &head };
            let z0 = z_from - ((z_from - z) * k) / legs;
            let z1 = z_from - ((z_from - z) * (k + 1.0)) / legs;
            let mut acc = 0.0;
            for q in 1..leg.len() {
                acc += js::hypot2(leg[q][0] - leg[q - 1][0], leg[q][1] - leg[q - 1][1]);
                self.pa.feed(leg[q][0], leg[q][1], z0 + ((z1 - z0) * acc) / l, self.ramp);
            }
            k += 1.0;
        }
        if (legs as i64) % 2 != 0 {
            for q in 1..back.len() {
                self.pa.feed(back[q][0], back[q][1], z, self.feed);
            }
        }
        self.ramps += 1;
        Ok(())
    }

    fn here_at(&self, z: f64) -> Option<P2> {
        self.pa.pos.filter(|p| (p[2] - z).abs() < 1e-9).map(|p| [p[0], p[1]])
    }

    /// `cut(pts, z)`: one pass (2D polyline) at z, linked from where the tool is when a short straight move allows it.
    fn cut(&mut self, pts: &[P2], z: f64) -> R {
        let s = pts[0];
        let here = self.here_at(z);
        let linked = match here {
            Some(h) => {
                js::hypot2(h[0] - s[0], h[1] - s[1]) <= self.link_max
                    && self.g.clear_line(h, s, z)
                    && (!self.even || self.stock_clear(h, s, z))
            }
            None => false,
        };
        if let (true, Some(h)) = (linked, here) {
            self.pa.feed(s[0], s[1], z, self.feed);
            self.stamp(h, s, z);
        } else if self.even {
            self.enter_even(pts, z)?;
        } else {
            self.enter(pts, z)?;
        }
        for q in 1..pts.len() {
            self.pa.feed(pts[q][0], pts[q][1], z, self.feed);
            self.stamp(pts[q - 1], pts[q], z);
        }
        self.cut_len += path_length(pts);
        self.passes += 1;
        Ok(())
    }

    fn stamp(&mut self, u: P2, v: P2, z: f64) {
        if self.even {
            self.g.stamp_path(u, v, z);
        } else {
            self.g.stamp_line(u, v, z);
        }
    }

    /// `emptyNear(x, y, z, r)`: is there no stock above z (more than minStock) within r of the point?
    fn empty_near(&self, x: f64, y: f64, z: f64, r: f64) -> bool {
        let (i, j) = (self.g.ix(x) as i64, self.g.iy(y) as i64);
        let k = js::max(0.0, (r / self.g.g).floor()) as i64;
        let tol = js::max(self.min_stock, 1e-3);
        for dj in -k..=k {
            for di in -k..=k {
                let (a, b) = (i + di, j + dj);
                if a >= 0
                    && b >= 0
                    && a < self.g.nx as i64
                    && b < self.g.ny as i64
                    && js::hypot2(di as f64, dj as f64) * self.g.g <= r
                    && self.g.s.get(b as usize * self.g.nx + a as usize).copied().unwrap_or(f64::NAN) > z + tol
                {
                    return false;
                }
            }
        }
        true
    }

    /// `stockClear(a, b, z)`: a straight move at z that bites no more stock than a pass does.
    fn stock_clear(&self, a: P2, b: P2, z: f64) -> bool {
        let n = js::max(1.0, (js::hypot2(b[0] - a[0], b[1] - a[1]) / self.g.g).ceil()) as i64;
        for k in 0..=n {
            let u = k as f64 / n as f64;
            if !self.empty_near(a[0] + (b[0] - a[0]) * (k as f64) / n as f64, a[1] + (b[1] - a[1]) * u, z, self.bite_free) {
                return false;
            }
        }
        true
    }

    /// `enterEven(pts, z)`: down at the start of an even-load pass: in the open straight down, else a ramp.
    fn enter_even(&mut self, pts: &[P2], z: f64) -> R {
        let s = pts[0];
        let (i, j) = (self.g.ix(s[0]), self.g.iy(s[1]));
        if !self.empty_near(s[0], s[1], z, self.bite_free) {
            return self.enter(pts, z);
        }
        if self.pa.pos.is_none() {
            self.pa.rapid(s[0], s[1], self.clearance);
        } else {
            self.pa.rapid_z(self.retract);
            self.pa.rapid(s[0], s[1], self.retract);
        }
        let touch = self.g.touch(i, j);
        self.pa.rapid_z(js::min(self.retract, js::max(z, touch) + self.feed_height()));
        self.pa.feed_z(z, self.plunge)?;
        Ok(())
    }

    /// `helixDown(c, er, z)`: into a closed place: a helix of radius er about c, from just above the stock there.
    fn helix_down(&mut self, c: P2, er: f64, z: f64) -> R {
        let s = [c[0] + er, c[1]];
        let mut z_top = z;
        for k in 0..16 {
            let a = (k as f64 * std::f64::consts::PI) / 8.0;
            z_top = js::max(z_top, self.g.touch(self.g.ix(c[0] + er * js::cos(a)), self.g.iy(c[1] + er * js::sin(a))));
        }
        if self.pa.pos.is_none() {
            self.pa.rapid(s[0], s[1], self.clearance);
        } else {
            self.pa.rapid_z(self.retract);
            self.pa.rapid(s[0], s[1], self.retract);
        }
        let from = js::min(self.retract, z_top + self.feed_height());
        self.pa.rapid_z(from);
        let circ = o::circle(c, er, true, 0.0);
        let pitch = 2.0 * std::f64::consts::PI * er * self.tan_a;
        let turns = js::max(1.0, ((from - z) / pitch).ceil());
        if !(turns < 1e7) {
            return Err("Invalid array length".to_string());
        }
        let prims: Vec<Value> = (0..turns as usize).map(|_| circ.clone()).collect();
        self.pa.ramp(&prims, from, z, self.plunge);
        self.pa.loop_(std::slice::from_ref(&circ), z, self.feed);
        let around: Vec<P2> = (0..33)
            .map(|k| {
                let a = (k as f64 * std::f64::consts::PI) / 16.0;
                [c[0] + er * js::cos(a), c[1] + er * js::sin(a)]
            })
            .collect();
        for k in 1..around.len() {
            self.stamp(around[k - 1], around[k], z);
        }
        self.ramps += 1;
        Ok(())
    }

    /// `tooNarrow(z, allowed)`: how many places of empty space in the part, wide enough to matter, the tool cannot reach at z.
    fn too_narrow(&self, z: f64, allowed: &[u8]) -> usize {
        let (nx, ny) = (self.g.nx, self.g.ny);
        let n = nx * ny;
        let tol = js::max(self.min_stock, 1e-3);
        let gv = self.g.g;
        let model: Vec<bool> = (0..n).map(|k| self.g.hm.get(k).copied().unwrap_or(f64::NAN) > z - 1e-3).collect();
        let d_model = distance2(&model.iter().map(|v| if *v { 0.0 } else { f64::NEG_INFINITY }).collect::<Vec<f64>>(), nx, ny);
        let d_tool = distance2(&allowed.iter().map(|v| if *v != 0 { 0.0 } else { f64::NEG_INFINITY }).collect::<Vec<f64>>(), nx, ny);
        let film = ((self.p_leave() + self.g.m) / gv).powi(2);
        let out = ((self.r + gv) / gv).powi(2);
        let s_at = |k: usize| self.g.s.get(k).copied().unwrap_or(f64::NAN);
        let cand = |k: usize| s_at(k) > z + tol && !model[k] && d_model[k] > film && d_tool[k] > out;
        let mut seen = vec![false; n];
        let mut places = 0;
        for s in 0..n {
            if seen[s] || !cand(s) {
                continue;
            }
            let mut list = vec![s];
            seen[s] = true;
            let mut q = 0;
            while q < list.len() {
                let k = list[q];
                let i = k % nx;
                let nb: [i64; 4] = [
                    if i > 0 { k as i64 - 1 } else { -1 },
                    if i < nx - 1 { k as i64 + 1 } else { -1 },
                    k as i64 - nx as i64,
                    k as i64 + nx as i64,
                ];
                for m in nb {
                    if m >= 0 && (m as usize) < n && !seen[m as usize] && cand(m as usize) {
                        seen[m as usize] = true;
                        list.push(m as usize);
                    }
                }
                q += 1;
            }
            if list.len() as f64 * gv * gv > 0.6 * self.r * self.r {
                places += 1;
            }
        }
        places
    }
    fn p_leave(&self) -> f64 {
        pn(&self.p, "leave")
    }

    /// `rowsAt(z, within)`: straight rows a stepover apart over the allowed points at z (only where `within` says).
    fn rows_at(&mut self, z: f64, within: Option<&dyn Fn(i64, i64) -> bool>) -> R {
        let (nx, ny) = (self.g.nx as i64, self.g.ny as i64);
        let step = if within.is_some() { self.ns.min(2) } else { self.ns }.max(1);
        let mut j = 0;
        while j < ny {
            let row = j;
            j += step;
            let ok = |i: i64, jj: i64| match within {
                Some(w) => w(i, jj),
                None => self.g.allowed(i as usize, jj as usize, z),
            };
            let mut pieces: Vec<[i64; 2]> = Vec::new();
            let mut i = 0;
            while i < nx {
                if !ok(i, row) {
                    i += 1;
                    continue;
                }
                let mut e = i;
                while e + 1 < nx && ok(e + 1, row) {
                    e += 1;
                }
                let (mut from, mut last) = (-1i64, -1i64);
                let (pad, gap) = (self.pad, self.gap);
                let mut flush = |from: &mut i64, last: i64, pieces: &mut Vec<[i64; 2]>| {
                    if *from >= 0 {
                        pieces.push([i.max(*from - pad), e.min(last + pad)]);
                    }
                    *from = -1;
                };
                for k in i..=e {
                    if !self.g.needed(k as usize, row as usize, z, self.min_stock, false) {
                        continue;
                    }
                    if from >= 0 && k - last > gap {
                        flush(&mut from, last, &mut pieces);
                    }
                    if from < 0 {
                        from = k;
                    }
                    last = k;
                }
                flush(&mut from, last, &mut pieces);
                i = e + 1;
            }
            if pieces.is_empty() {
                continue;
            }
            let mut merged: Vec<[i64; 2]> = Vec::new();
            for pc in pieces {
                match merged.last_mut() {
                    Some(m) if pc[0] <= m[1] => m[1] = m[1].max(pc[1]),
                    _ => merged.push(pc),
                }
            }
            let y = self.g.y(row as usize);
            let list: Vec<[i64; 2]> = if self.flip { merged.iter().rev().map(|[a, b]| [*b, *a]).collect() } else { merged };
            for [mut a, mut b] in list {
                if a == b {
                    continue;
                }
                if self.g.touch(a as usize, row as usize) > z + 1e-9 && !(self.g.touch(b as usize, row as usize) > z + 1e-9) {
                    std::mem::swap(&mut a, &mut b);
                }
                let pts = [[self.g.x(a as usize), y], [self.g.x(b as usize), y]];
                self.cut(&pts, z)?;
            }
            self.flip = !self.flip;
        }
        Ok(())
    }

    /// `outlineAt(z)`: the outline of the allowed area at z, where stock is still left along it.
    fn outline_at(&mut self, z: f64) -> R {
        for line in self.g.outline(z) {
            if line.len() < 2 {
                continue;
            }
            let mut need: Vec<bool> =
                line.iter().map(|q| self.g.needed(self.g.ix(q[0]), self.g.iy(q[1]), z, self.min_stock, true)).collect();
            {
                let (mut last, mut run) = (-1i64, 0.0);
                for k in 0..line.len() {
                    if k > 0 {
                        run += js::hypot2(line[k][0] - line[k - 1][0], line[k][1] - line[k - 1][1]);
                    }
                    if !need[k] {
                        continue;
                    }
                    if last >= 0 && run <= 2.0 * self.tool_d {
                        for q in (last as usize + 1)..k {
                            need[q] = true;
                        }
                    }
                    last = k as i64;
                    run = 0.0;
                }
            }
            let mut from = -1i64;
            let mut parts: Vec<Vec<P2>> = Vec::new();
            for k in 0..=line.len() {
                if k < line.len() && need[k] {
                    if from < 0 {
                        from = k as i64;
                    }
                    continue;
                }
                if from >= 0 {
                    let lo = js::max(0.0, from as f64 - 1.0) as usize;
                    let hi = js::min(line.len() as f64, k as f64 + 1.0) as usize;
                    parts.push(line[lo..hi.max(lo)].to_vec());
                    from = -1;
                }
            }
            for part in parts {
                let pts = simplify2(&part, 0.4 * self.g.g);
                if path_length(&pts) < js::max(self.g.g, self.tool_d / 4.0) {
                    continue;
                }
                self.cut(&pts, z)?;
            }
        }
        Ok(())
    }

    /// `evenLevel(z, deepLevel)`: one level by even load: the curved passes of every region, rows where a region is too narrow,
    /// then the edge of the model.
    fn even_level(&mut self, z: f64, deep_level: bool) -> R {
        let (nx, ny) = (self.g.nx, self.g.ny);
        let n = nx * ny;
        let tol = js::max(self.min_stock, 1e-3);
        let mut allowed = vec![0u8; n];
        let mut mat = vec![0u8; n];
        for k in 0..n {
            allowed[k] = u8::from(self.g.t.get(k).copied().unwrap_or(f64::NAN) <= z + 1e-9);
            mat[k] = u8::from(self.g.s.get(k).copied().unwrap_or(f64::NAN) > z + tol);
        }
        let mut cleared = opened(&mat, nx, ny, 1.5);
        for c in cleared.iter_mut() {
            *c = u8::from(*c == 0);
        }
        let ras = RegionRaster { cols: nx, rows: ny, cell: self.g.g, x0: self.g.x0, y0: self.g.y0, allowed: allowed.clone(), cleared };
        let got = region_passes(&ras, self.r, self.even_w, Some(0.5 * self.r))?;
        for reg in &got.regions {
            if reg.passes.is_empty() {
                continue;
            }
            let mut first = true;
            match reg.entry {
                Some((c, er)) if er > js::max(0.05, self.g.g) => self.helix_down(c, er, z)?,
                Some(_) => first = false,
                None => {}
            }
            for (q, lp) in reg.passes.iter().enumerate() {
                let closed = reg.closed.get(q).copied().unwrap_or(false);
                let mut pts: Vec<P2> = lp.clone();
                if closed {
                    if let Some(f) = lp.first() {
                        pts.push(*f);
                    }
                }
                let s = pts[0];
                let here = self.here_at(z);
                let down = reg.down.get(q).copied().unwrap_or(false);
                let linked = match here {
                    Some(h) => first && down && self.g.clear_line(h, s, z) && self.stock_clear(h, s, z),
                    None => false,
                };
                if let (true, Some(h)) = (linked, here) {
                    self.pa.feed(s[0], s[1], z, self.feed);
                    self.stamp(h, s, z);
                } else {
                    self.enter_even(&pts, z)?;
                }
                first = true;
                for k in 1..pts.len() {
                    self.pa.feed(pts[k][0], pts[k][1], z, self.feed);
                    self.stamp(pts[k - 1], pts[k], z);
                }
                self.cut_len += path_length(&pts);
                self.passes += 1;
            }
        }
        for reg in &got.tight {
            let [bx, by, w, h] = reg.box_;
            let before = self.passes;
            let within = |i: i64, j: i64| {
                i >= bx && j >= by && i < bx + w && j < by + h && reg.mask.get(((j - by) * w + (i - bx)) as usize).copied() == Some(1)
            };
            self.rows_at(z, Some(&within))?;
            if self.passes > before {
                self.narrow += 1;
            }
        }
        self.outline_at(z)?;
        if deep_level && self.keep == 0.0 {
            self.unreached = self.unreached.max(self.too_narrow(z, &allowed));
        }
        Ok(())
    }
}

/// `rough(op, ctx, P, rest)`.
fn rough(op: &Value, ctx: &mut Ctx, pa: &mut Path, rest: bool) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let tool_d = pn(&tool, "d");
    let r = tool_d / 2.0;
    if !["flat", "bull", "ball", "face"].contains(&jv::s(&tool, "kind")) {
        return Err(t("mfg.rough.tool", &[]));
    }
    let st = &model.stock;
    let top = st.max[2];
    let bottom = js::max(opt_num(&p, "bottom").unwrap_or(model.bottom), st.min[2] - 50.0);
    let mut clearance = top + pn(&p, "clearance");
    let mut retract = js::min(clearance, top + pn(&p, "retract"));
    if let Some(c) = ctx.clamp_z {
        clearance = js::max(clearance, c);
        retract = js::max(retract, c);
    }
    if rest && !ctx.has_sim() {
        ctx.warn(t("mfg.rest.no_sim", &[]), None);
    }
    let leave = pn(&p, "leave");
    let shared_keep = ctx.shared.extra.get("keepBeyond").and_then(Value::as_f64).unwrap_or(0.0);
    let mut keep = if jv::truthy(p.get("keepBeyond")) {
        pn(&p, "keepBeyond")
    } else if rest {
        shared_keep
    } else {
        0.0
    };
    if keep > 0.0 && bottom - st.min[2] < 1.0 - 1e-9 {
        ctx.warn(t("mfg.keep.warn.no_base", &[]), None);
        keep = 0.0;
    }
    if keep > 0.0 && keep < tool_d + leave + 1.0 {
        keep = tool_d + leave + 1.0;
        ctx.warn(t("mfg.keep.warn.widened", &[("width", F::S(fmt(keep)))]), None);
    }
    if keep > 0.0 {
        ctx.shared.extra.insert("keepBeyond".to_string(), jv::num(keep));
    }
    let even = !rest && jv::s(&p, "clearing") == "even";
    let gs = GridStock { kind: st.kind.clone(), min: st.min, max: st.max, c: st.c.unwrap_or([0.0, 0.0]), r: st.r.unwrap_or(0.0) };
    let grid = {
        let c: &Ctx = ctx;
        let stock = |x: f64, y: f64, rr: f64| c.stock_at(x, y, rr);
        let o = GridOpts {
            leave,
            bottom,
            stock_at: if c.has_sim() { Some(&stock) } else { None },
            max_points: if even { 300000.0 } else { 600_000.0 },
            cell: if jv::truthy(Some(&jv::num(c.cell3d))) { c.cell3d } else { 0.0 },
            sim_cell: c.sim_cell(),
            keep,
        };
        RoughGrid::new(&gs, &model.mesh.positions, &model.mesh.indices, &tool, &o)
    };
    let g = grid.g;
    let mut s_top = f64::NEG_INFINITY;
    for &v in &grid.s {
        if v > s_top {
            s_top = v;
        }
    }
    if s_top == f64::NEG_INFINITY {
        ctx.warn(t("mfg.rough.nothing", &[]), None);
        return Ok(());
    }
    let mut flats: Vec<f64> = Vec::new();
    if jv::truthy(p.get("flats")) {
        for f in &model.faces {
            if model.is_floor(f) {
                flats.push(jv::n(&jv::obj(vec![("z", jv::arr(f.get("o")).get(2).cloned().unwrap_or(Value::Null))]), "z") + leave);
            }
        }
    }
    let flute = pn(&tool, "fluteLen");
    let deep = if even {
        opt_num(&p, "deepStep").unwrap_or_else(|| js::min(if flute > 0.0 { flute } else { 2.0 * tool_d }, 2.0 * tool_d))
    } else {
        pn(&p, "stepdown")
    };
    let fine = if even { js::min(deep, opt_num(&p, "fineStep").unwrap_or(deep / 4.0)) } else { 0.0 };
    let zs = levels_of(js::min(top, s_top), bottom, deep, &flats);
    if zs.is_empty() {
        ctx.warn(t("mfg.rough.nothing", &[]), None);
        return Ok(());
    }
    if top - bottom > flute {
        ctx.warn(t("mfg.rough.deep", &[("depth", F::S(fmt(top - bottom))), ("flute", F::S(fmt(flute)))]), None);
    }
    let ns = js::max(1.0, js::round((pn(&p, "stepover") * tool_d) / g)) as i64;
    let pad = (r / g).ceil() as i64 + 1;
    let gap = ((2.0 * tool_d) / g).ceil() as i64;
    let tan_a = js::tan((pn(&p, "rampAngle") * std::f64::consts::PI) / 180.0);
    let ramp_span = 2.0 * tool_d;
    let link_max = 2.5 * ns as f64 * g + 1e-9;
    let even_w = if even { js::min(0.9 * r, js::max(g, opt_num(&p, "evenWidth").unwrap_or(0.15) * tool_d)) } else { 0.0 };
    let bite_free = js::max(0.0, r - even_w - 1.5 * g);
    let progress = ctx.progress.clone();
    let wall_extra = grid.m;
    let kept_area = grid.kept_area;
    let mut rr = Rough {
        g: grid,
        pa,
        p: p.clone(),
        tool_d,
        r,
        feed: pn(&sp, "feed"),
        plunge: pn(&sp, "plunge"),
        ramp: pn(&sp, "ramp"),
        clearance,
        retract,
        even,
        keep,
        ns,
        pad,
        gap,
        tan_a,
        ramp_span,
        link_max,
        min_stock: pn(&p, "minStock"),
        even_w,
        bite_free,
        plunges: 0,
        ramps: 0,
        cut_len: 0.0,
        passes: 0,
        flip: false,
        narrow: 0,
        unreached: 0,
    };
    let mut fine_levels = 0usize;
    let mut warn_even: Vec<String> = Vec::new();
    if even {
        let mut above = js::min(top, s_top);
        let (mut step_up, mut small) = (0.0, 0usize);
        for (k, &z) in zs.iter().enumerate() {
            if let Some(pg) = &progress {
                pg(k as f64 / zs.len() as f64);
            }
            rr.even_level(z, true)?;
            let nf = js::max(1.0, ((above - z) / fine - 1e-9).ceil());
            if !(nf < 1e7) {
                return Err("Invalid array length".to_string());
            }
            let n = nf as i64;
            for q in 1..n {
                let before = rr.passes;
                rr.even_level(z + ((above - z) * q as f64) / nf, false)?;
                if rr.passes > before {
                    small += 1;
                    if q == 1 {
                        step_up = js::max(step_up, above - z - (above - z) / nf);
                    }
                }
            }
            above = z;
            if rr.pa.pos.is_some() {
                rr.pa.rapid_z(retract);
            }
        }
        fine_levels = small;
        let deepest = js::max(step_up, js::min(deep, js::min(top, s_top) - bottom));
        if flute > 0.0 && deepest > flute + 1e-9 {
            warn_even.push(t("mfg.rough.even.flute", &[("depth", F::S(fmt(deepest))), ("flute", F::S(fmt(flute)))]));
        }
        if rr.narrow > 0 {
            warn_even.push(t("mfg.rough.even.rows", &[]));
        }
        if rr.unreached > 0 {
            warn_even.push(t("mfg.rough.even.unreached", &[("n", F::N(rr.unreached as f64)), ("d", F::S(fmt(tool_d)))]));
        }
    } else {
        for &z in &zs {
            rr.rows_at(z, None)?;
            rr.outline_at(z)?;
            if rr.pa.pos.is_some() {
                rr.pa.rapid_z(retract);
            }
        }
    }
    let (plunges, ramps, cut_len, passes) = (rr.plunges, rr.ramps, rr.cut_len, rr.passes);
    let moved = rr.pa.pos.is_some();
    if moved {
        rr.pa.rapid_z(clearance);
    }
    drop(rr);
    for w in warn_even {
        ctx.warn(w, None);
    }
    if even {
        ctx.info_set("fineLevels", jv::unum(fine_levels));
        ctx.info_set("deepStep", jv::num(deep));
        ctx.info_set("fineStep", jv::num(fine));
        ctx.info_set("evenWidth", jv::num(even_w));
    }
    if !moved {
        ctx.warn(t(if rest { "mfg.rest.nothing" } else { "mfg.rough.nothing" }, &[]), None);
        return Ok(());
    }
    if plunges > 0 {
        ctx.warn(t("mfg.rough.plunges", &[("n", F::N(plunges as f64))]), None);
    }
    if kept_area != 0.0 && !kept_area.is_nan() {
        ctx.info_set("kept", jv::num(kept_area * (top - bottom)));
    }
    ctx.info_set("levels", jv::unum(zs.len()));
    ctx.info_set("passes", jv::unum(passes));
    ctx.info_set("cell", jv::num(g));
    ctx.info_set("wallExtra", jv::num(wall_extra));
    ctx.info_set("ramps", jv::unum(ramps));
    ctx.info_set("plunges", jv::unum(plunges));
    ctx.info_set("cutLength", jv::num(cut_len));
    Ok(())
}

/// `opRough3d(op, ctx, P)`.
pub fn op_rough3d(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    rough(op, ctx, pa, false)
}
/// `opRest3d(op, ctx, P)`.
pub fn op_rest3d(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    rough(op, ctx, pa, true)
}
/// `ROUGH_OPS`.
pub fn rough_ops() -> Vec<(&'static str, OpFn)> {
    vec![("rough3d", op_rough3d), ("rest3d", op_rest3d)]
}
