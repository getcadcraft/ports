//! cam-turn.js — PartCraft's lathe toolpaths: the spinning part's outline from the model, the tool's edge, where the
//! tool's reference point may go, the stock on the lathe, the grooves of the outline and the lathe state shared by the
//! turning operations. The operations themselves (`opTurn*`) stand on the operation context and are not here.

use crate::cam_tools::kind_lathe;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::HashMap;

type P2 = [f64; 2];
const DEG: f64 = std::f64::consts::PI / 180.0;
/// `GOUGE_TOL`: a slab where the stock is under the outline by more than this (mm) is a gouge.
pub const GOUGE_TOL: f64 = 0.02;

/// The outline of the spinning part: radius per slab `[z0 + k dz, z0 + (k+1) dz)`, -Infinity where there is no part.
#[derive(Clone, Debug)]
pub struct Profile {
    pub z0: f64,
    pub dz: f64,
    pub n: usize,
    pub r: Vec<f64>,
}

/// `spunProfile(model, c, zA, zB, dz)`: `positions` (x y z per vertex, as the f32 mesh holds them) and `indices` are the model's mesh.
pub fn spun_profile<T: Copy + Into<f64>>(positions: &[T], indices: &[u32], c: P2, z_a: f64, z_b: f64, dz: f64) -> Profile {
    let n = js::max(1.0, ((z_b - z_a) / dz).ceil()) as usize;
    let mut r2 = vec![-1.0; n];
    let mut put = |k: i64, x: f64, y: f64| {
        if k < 0 || k >= n as i64 {
            return;
        }
        let d = (x - c[0]) * (x - c[0]) + (y - c[1]) * (y - c[1]);
        if d > r2[k as usize] {
            r2[k as usize] = d;
        }
    };
    let pv = |a: usize| [positions[a].into(), positions[a + 1].into(), positions[a + 2].into()];
    let slab = |z: f64| ((z - z_a) / dz - 1e-7).floor();
    let mut tr = 0;
    while tr + 2 < indices.len() {
        let v = [pv(indices[tr] as usize * 3), pv(indices[tr + 1] as usize * 3), pv(indices[tr + 2] as usize * 3)];
        tr += 3;
        let zmin = js::min(js::min(v[0][2], v[1][2]), v[2][2]);
        let zmax = js::max(js::max(v[0][2], v[1][2]), v[2][2]);
        let k0 = js::max(0.0, slab(zmin));
        let k1 = js::min(n as f64 - 1.0, slab(zmax));
        for vv in &v {
            put(js::min(n as f64 - 1.0, js::max(0.0, slab(vv[2]))) as i64, vv[0], vv[1]);
        }
        if k1 == k0 {
            continue;
        }
        let eps = dz * 1e-6;
        for e in 0..3 {
            let (a, b) = (v[e], v[(e + 1) % 3]);
            if (b[2] - a[2]).abs() < 1e-15 {
                continue;
            }
            let lo = js::min(a[2], b[2]);
            let hi = js::max(a[2], b[2]);
            let mut k = js::max(k0, ((lo - z_a) / dz).ceil());
            while k <= k1 + 1.0 {
                let zp = z_a + k * dz;
                if !(zp <= lo + eps || zp >= hi - eps) {
                    let f = (zp - a[2]) / (b[2] - a[2]);
                    let x = a[0] + (b[0] - a[0]) * f;
                    let y = a[1] + (b[1] - a[1]) * f;
                    put(k as i64 - 1, x, y);
                    put(k as i64, x, y);
                }
                k += 1.0;
            }
        }
    }
    let r = r2.iter().map(|&q| if q < 0.0 { f64::NEG_INFINITY } else { q.sqrt() }).collect();
    Profile { z0: z_a, dz, n, r }
}

/// A lathe tool as its lower edge: `b(u)` the edge's height at u from the reference point, `tip` (reference point minus
/// programmed point), `u_min`/`u_max` where `b` is finite, `w` the width.
pub struct ToolShape {
    pub kind: &'static str,
    pub w: f64,
    pub rn: f64,
    pub b: Box<dyn Fn(f64) -> f64>,
    pub tip_dr: f64,
    pub tip_dz: f64,
    pub u_min: f64,
    pub u_max: f64,
}

/// `toolShape(tool, grow)`: `grow` adds stock to leave all round (the same reference point).
pub fn tool_shape(tool: &Value, grow: f64) -> ToolShape {
    let kind = jv::s(tool, "kind");
    if kind == "groove" {
        let w = jv::n(tool, "d");
        let h = w / 2.0 + grow;
        let cr_in = if jv::truthy(tool.get("cornerR")) { jv::n(tool, "cornerR") } else { 0.0 };
        let cr = js::max(0.0, js::min(cr_in, w / 2.0));
        let flat = w / 2.0 - cr;
        let rho = cr + grow;
        let b: Box<dyn Fn(f64) -> f64> = if cr > 0.0 && rho > 0.0 {
            Box::new(move |u| {
                let a = u.abs();
                if a > h + 1e-12 {
                    return f64::INFINITY;
                }
                if a <= flat { -grow } else { cr - js::max(0.0, rho * rho - (a - flat) * (a - flat)).sqrt() }
            })
        } else {
            Box::new(move |u| if u.abs() <= h + 1e-12 { -grow } else { f64::INFINITY })
        };
        return ToolShape { kind: "groove", w, rn: cr, b, tip_dr: 0.0, tip_dz: w / 2.0, u_min: -h, u_max: h };
    }
    if kind == "drill" {
        return ToolShape {
            kind: "drill",
            w: jv::n(tool, "d"),
            rn: f64::NAN,
            b: Box::new(|u| if u >= 0.0 { f64::NEG_INFINITY } else { f64::INFINITY }),
            tip_dr: 0.0,
            tip_dz: 0.0,
            u_min: 0.0,
            u_max: f64::INFINITY,
        };
    }
    let rn = jv::n(tool, "cornerR");
    let rho = rn + grow;
    let tl = jv::n(tool, "lead");
    let lead = js::min(tl, 179.0) * DEG;
    let beta = js::max(1.0, 180.0 - tl - jv::n(tool, "angle")) * DEG;
    let (u_t, b_t, tb) = (rho * beta.sin(), -rho * beta.cos(), beta.tan());
    let open = tl >= 90.0;
    let u_l = if open { -rho } else { -rho * lead.sin() };
    let b_l = if open { 0.0 } else { -rho * lead.cos() };
    let tlt = if open { 0.0 } else { lead.tan() };
    let b = move |u: f64| {
        if u < u_l - 1e-12 {
            return if open { f64::INFINITY } else { b_l + (u_l - u) * tlt };
        }
        if u <= u_t {
            return -js::max(0.0, rho * rho - u * u).sqrt();
        }
        b_t + (u - u_t) * tb
    };
    ToolShape {
        kind: "turn",
        w: 2.0 * rn,
        rn,
        b: Box::new(b),
        tip_dr: rn,
        tip_dz: rn,
        u_min: if open { -rho } else { f64::NEG_INFINITY },
        u_max: f64::INFINITY,
    }
}

/// `dropShape(prof, shape)`: the smallest radius the tool's reference point may have at each slab centre (-Infinity where
/// nothing is in the way).
pub fn drop_shape(prof: &Profile, shape: &ToolShape) -> Vec<f64> {
    let (n, dz) = (prof.n as i64, prof.dz);
    let r = &prof.r;
    let mut rc = vec![f64::NEG_INFINITY; prof.n];
    let b_low = |u: f64| js::min(js::min((shape.b)(u - dz), (shape.b)(u)), (shape.b)(u + dz));
    let j0 = if shape.u_min.is_finite() { (shape.u_min / dz).floor() as i64 - 1 } else { -n };
    let j1 = if shape.u_max.is_finite() { (shape.u_max / dz).ceil() as i64 + 1 } else { n };
    let lo = (-n).max(j0);
    let hi = n.min(j1);
    let bb: Vec<f64> = (lo..=hi).map(|d| b_low(d as f64 * dz)).collect();
    let mut r_top = f64::NEG_INFINITY;
    for &v in r.iter() {
        if v > r_top {
            r_top = v;
        }
    }
    for k in 0..n {
        let mut m = f64::NEG_INFINITY;
        let a = 0i64.max(k + lo);
        let e = (n - 1).min(k + hi);
        let mut j = a;
        while j <= e {
            let rj = r[j as usize];
            if rj != f64::NEG_INFINITY {
                let b = bb[(j - k - lo) as usize];
                if j > k && shape.u_max == f64::INFINITY && r_top - b <= m && b > 0.0 {
                    break;
                }
                let v = rj - b;
                if v > m {
                    m = v;
                }
            }
            j += 1;
        }
        rc[k as usize] = m;
    }
    rc
}

/// The stock on the lathe: its radius per slab, lowered by what the tool sweeps.
#[derive(Clone, Debug)]
pub struct LatheStock {
    pub r_prof: Vec<f64>,
    pub n: usize,
    pub dz: f64,
    pub z0: f64,
    pub r_max: f64,
    pub s: Vec<f64>,
}

impl LatheStock {
    /// `new LatheStock(prof, rStock, zTop)`.
    pub fn new(prof: &Profile, r_stock: f64, z_top: f64) -> Self {
        let mut st = LatheStock { r_prof: prof.r.clone(), n: prof.n, dz: prof.dz, z0: prof.z0, r_max: r_stock, s: vec![0.0; prof.n] };
        for k in 0..prof.n {
            st.s[k] = if st.z_of(k as i64) <= z_top + 1e-9 { r_stock } else { 0.0 };
        }
        st
    }
    pub fn z_of(&self, k: i64) -> f64 {
        self.z0 + (k as f64 + 0.5) * self.dz
    }
    pub fn k_of(&self, z: f64) -> i64 {
        js::max(0.0, js::min(self.n as f64 - 1.0, ((z - self.z0) / self.dz).floor())) as i64
    }
    /// `stamp(shape, z, r)`: lower the stock under the tool's shape with its reference point at (z, r).
    pub fn stamp(&mut self, shape: &ToolShape, z: f64, r: f64) {
        let k = self.k_of(z);
        let (n, r_max, dz) = (self.n as i64, self.r_max, self.dz);
        let h = dz / 2.0;
        let b_high = |u: f64| js::max(js::max((shape.b)(u - h + 1e-9), (shape.b)(u)), (shape.b)(u + h - 1e-9));
        let mut idle = 0;
        let mut j = k;
        while j < n {
            let u = self.z_of(j) - z;
            let b = b_high(u);
            if b == f64::INFINITY {
                if u > h {
                    break;
                }
                j += 1;
                continue;
            }
            let v = js::max(0.0, r + b);
            if v < self.s[j as usize] {
                self.s[j as usize] = v;
                idle = 0;
            } else if u > shape.w {
                idle += 1;
                if idle > 24 {
                    break;
                }
            }
            if u > shape.w && v >= r_max {
                break;
            }
            j += 1;
        }
        idle = 0;
        let mut j = k - 1;
        while j >= 0 {
            let u = self.z_of(j) - z;
            let b = b_high(u);
            if b == f64::INFINITY {
                if u < -h {
                    break;
                }
                j -= 1;
                continue;
            }
            let v = js::max(0.0, r + b);
            if v < self.s[j as usize] {
                self.s[j as usize] = v;
                idle = 0;
            } else if -u > shape.w {
                idle += 1;
                if idle > 24 {
                    break;
                }
            }
            if -u > shape.w && v >= r_max {
                break;
            }
            j -= 1;
        }
    }
    /// `sweep(shape, a, b)`: sweep the reference point from `a = (z0, r0)` to `b = (z1, r1)`.
    pub fn sweep(&mut self, shape: &ToolShape, a: P2, b: P2) {
        let m = js::max(1.0, js::max(((b[0] - a[0]).abs() / (self.dz / 2.0)).ceil(), ((b[1] - a[1]).abs() / 0.25).ceil())) as i64;
        for i in 0..=m {
            self.stamp(shape, a[0] + ((b[0] - a[0]) * i as f64) / m as f64, a[1] + ((b[1] - a[1]) * i as f64) / m as f64);
        }
    }
    /// `volume()`: volume of the stock above the axis (mm³).
    pub fn volume(&self) -> f64 {
        let mut v = 0.0;
        for k in 0..self.n {
            v += std::f64::consts::PI * self.s[k] * self.s[k] * self.dz;
        }
        v
    }
    /// `gouges(tol)`: slabs where the stock is under the part's outline by more than tol → `[(z, depth)]`.
    pub fn gouges(&self, tol: f64) -> Vec<P2> {
        let mut out = Vec::new();
        for k in 0..self.n {
            let rp = self.r_prof[k];
            if rp > f64::NEG_INFINITY && self.s[k] < rp - tol {
                out.push([self.z_of(k as i64), rp - self.s[k]]);
            }
        }
        out
    }
    /// `maxIn(z, h)`: the largest stock radius over the slabs within [z - h, z + h].
    pub fn max_in(&self, z: f64, h: f64) -> f64 {
        let mut m = 0.0;
        for j in self.k_of(z - h)..=self.k_of(z + h) {
            if self.s[j as usize] > m {
                m = self.s[j as usize];
            }
        }
        m
    }
}

/// A groove of the outline: `[za, zb]` its span, `level` the lower of its sides, `floor` its bottom.
#[derive(Clone, Copy, Debug)]
pub struct Groove {
    pub za: f64,
    pub zb: f64,
    pub level: f64,
    pub floor: f64,
}

/// `findGrooves(prof, bottom, top, minDepth)`: the runs of the outline below both their sides by at least `min_depth`,
/// front first.
pub fn find_grooves(prof: &Profile, bottom: f64, top: f64, min_depth: f64) -> Vec<Groove> {
    let (r, dz, z0) = (&prof.r, prof.dz, prof.z0);
    let a = js::max(0.0, ((bottom - z0) / dz + 0.5).floor());
    let e = js::min(prof.n as f64 - 1.0, ((top - z0) / dz - 0.5).floor());
    if e - a < 2.0 {
        return Vec::new();
    }
    let (a, e) = (a as usize, e as usize);
    let mut before = vec![0.0; e - a + 1];
    let mut m = f64::NEG_INFINITY;
    for k in a..=e {
        m = js::max(m, r[k]);
        before[k - a] = m;
    }
    struct Run {
        lo: usize,
        hi: usize,
        level: f64,
        floor: f64,
        depth: f64,
    }
    let mut out = Vec::new();
    let mut after = f64::NEG_INFINITY;
    let mut run: Option<Run> = None;
    let close = |run: &mut Option<Run>, out: &mut Vec<Groove>| {
        if let Some(q) = run.take() {
            if q.depth >= min_depth - 1e-9 {
                out.push(Groove { za: z0 + q.lo as f64 * dz, zb: z0 + (q.hi + 1) as f64 * dz, level: q.level, floor: q.floor });
            }
        }
    };
    for k in (a..=e).rev() {
        after = js::max(after, r[k]);
        let level = js::min(before[k - a], after);
        let water = if r[k] > f64::NEG_INFINITY { level - r[k] } else { 0.0 };
        if !(water > 0.005) {
            close(&mut run, &mut out);
            continue;
        }
        let q = run.get_or_insert(Run { lo: k, hi: k, level, floor: r[k], depth: 0.0 });
        q.lo = k;
        q.level = js::max(q.level, level);
        q.floor = js::min(q.floor, r[k]);
        q.depth = js::max(q.depth, water);
    }
    close(&mut run, &mut out);
    out
}

/// `undercut(model, c, g)`: an overhanging wall: a triangle beside or in the groove, between its floor and its sides,
/// that looks towards the axis. The spun profile holds only the largest radius per slab, so it cannot see under an
/// overhang; the faces can.
pub fn undercut<T: Copy + Into<f64>>(positions: &[T], indices: &[u32], c: P2, g: &Groove) -> bool {
    let side = js::max(1.0, g.level - g.floor);
    let p = |i: usize| -> f64 { positions[i].into() };
    let mut vol = 0.0;
    let mut tr = 0;
    while tr + 2 < indices.len() {
        let (a, b, d) = (indices[tr] as usize * 3, indices[tr + 1] as usize * 3, indices[tr + 2] as usize * 3);
        vol += p(a) * (p(b + 1) * p(d + 2) - p(b + 2) * p(d + 1)) - p(a + 1) * (p(b) * p(d + 2) - p(b + 2) * p(d))
            + p(a + 2) * (p(b) * p(d + 1) - p(b + 1) * p(d));
        tr += 3;
    }
    let out = if vol < 0.0 { -1.0 } else { 1.0 };
    let mut tr = 0;
    while tr + 2 < indices.len() {
        let (a, b, d) = (indices[tr] as usize * 3, indices[tr + 1] as usize * 3, indices[tr + 2] as usize * 3);
        tr += 3;
        let z = (p(a + 2) + p(b + 2) + p(d + 2)) / 3.0;
        if z < g.za - side || z > g.zb + side {
            continue;
        }
        let x = (p(a) + p(b) + p(d)) / 3.0 - c[0];
        let y = (p(a + 1) + p(b + 1) + p(d + 1)) / 3.0 - c[1];
        let rad = js::hypot2(x, y);
        if !(rad > g.floor - 0.05 && rad < g.level - 0.05) {
            continue;
        }
        let (ux, uy, uz) = (p(b) - p(a), p(b + 1) - p(a + 1), p(b + 2) - p(a + 2));
        let (vx, vy, vz) = (p(d) - p(a), p(d + 1) - p(a + 1), p(d + 2) - p(a + 2));
        let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        let len = js::hypot3(nx, ny, nz);
        if len < 1e-12 {
            continue;
        }
        if out * (nx * x + ny * y) / (len * rad) < -0.2 && nz.abs() / len > 0.2 {
            return true;
        }
    }
    false
}

/// `thin2(pts, eps)`: thin a (z, r) polyline to a tolerance (Douglas–Peucker).
pub fn thin2(pts: &[P2], eps: f64) -> Vec<P2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack: Vec<(usize, usize)> = vec![(0, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let (a, b) = (pts[i], pts[j]);
        let lq = js::hypot2(b[0] - a[0], b[1] - a[1]);
        let mut md = 0.0;
        let mut mk: i64 = -1;
        for k in i + 1..j {
            let q = pts[k];
            let d = if lq < 1e-12 {
                js::hypot2(q[0] - a[0], q[1] - a[1])
            } else {
                ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])).abs() / lq
            };
            if d > md {
                md = d;
                mk = k as i64;
            }
        }
        if mk >= 0 && md > eps {
            keep[mk as usize] = true;
            stack.push((i, mk as usize));
            stack.push((mk as usize, j));
        }
    }
    pts.iter().enumerate().filter(|(k, _)| keep[*k]).map(|(_, p)| *p).collect()
}

/// The lathe's view of the part, made once per program and shared by its turning operations (`ctx.shared.lathe`).
#[derive(Clone, Debug)]
pub struct LatheState {
    pub c: P2,
    pub r_stock: f64,
    pub prof: Profile,
    pub stock: LatheStock,
    pub top: f64,
    pub bottom: f64,
    pub stock_top: f64,
    pub box_: bool,
    pub drops: HashMap<String, Vec<f64>>,
    /// `L.warnedBox`: the box-stock warning has been given
    pub warned_box: bool,
}

/// What `latheState` reads of the model: its (first) stock, its top and bottom and its mesh.
pub struct LatheModel<'a, T = f32> {
    /// `(centre, radius)` for a cylinder stock, None for a box.
    pub cylinder: Option<(P2, f64)>,
    pub stock_min: [f64; 3],
    pub stock_max: [f64; 3],
    pub top: f64,
    pub bottom: f64,
    pub positions: &'a [T],
    pub indices: &'a [u32],
}

/// `latheState(ctx)`.
pub fn lathe_state<T: Copy + Into<f64>>(m: &LatheModel<T>) -> LatheState {
    let (st_min, st_max) = (m.stock_min, m.stock_max);
    let c = match m.cylinder {
        Some((c, _)) => c,
        None => [(st_min[0] + st_max[0]) / 2.0, (st_min[1] + st_max[1]) / 2.0],
    };
    let r_stock = match m.cylinder {
        Some((_, r)) => r,
        None => js::hypot2(st_max[0] - st_min[0], st_max[1] - st_min[1]) / 2.0,
    };
    let z_b = st_max[2] + 1e-6;
    let low = js::min(st_min[2], m.bottom) - 25.0;
    let dz = js::min(0.1, js::max(0.01, (z_b - low) / 4000.0));
    let z_a = m.top - ((m.top - low) / dz).ceil() * dz;
    let prof = spun_profile(m.positions, m.indices, c, z_a, z_b, dz);
    let stock = LatheStock::new(&prof, r_stock, st_max[2]);
    LatheState {
        c,
        r_stock,
        prof,
        stock,
        top: m.top,
        bottom: m.bottom,
        stock_top: st_max[2],
        box_: m.cylinder.is_none(),
        drops: HashMap::new(),
        warned_box: false,
    }
}

impl LatheState {
    /// `dropFor(L, tool, grow)`: rc for a shape, kept per program (the same for every operation that uses the same tool and
    /// stock to leave).
    pub fn drop_for(&mut self, tool: &Value, grow: f64) -> &Vec<f64> {
        let part = |k: &str| -> String {
            match tool.get(k) {
                Some(Value::Null) | None => String::new(),
                Some(v) => jv::as_num(Some(v)).map(js::num_str).unwrap_or_else(|| v.as_str().unwrap_or("").to_string()),
            }
        };
        let key = [part("id"), part("kind"), part("d"), part("cornerR"), part("angle"), part("lead"), js::num_str(grow)].join("/");
        if !self.drops.contains_key(&key) {
            let v = drop_shape(&self.prof, &tool_shape(tool, grow));
            self.drops.insert(key.clone(), v);
        }
        &self.drops[&key]
    }
    /// `outline(L, rc, zStop, eps)`: the outline as reference-point positions from the front of the part back to `z_stop`:
    /// `[(z, r)]`, z falling. `rc` is the drop for the tool grown by the stock to leave.
    pub fn outline(&self, rc: &[f64], z_stop: f64, eps: f64) -> Vec<P2> {
        let s = &self.stock;
        let mut pts = Vec::new();
        let mut k = s.k_of(self.top + 1e-6);
        while k >= 0 {
            let z = s.z_of(k);
            if z < z_stop - 1e-9 {
                break;
            }
            let v = rc[k as usize];
            pts.push([z, js::max(0.0, if v == f64::NEG_INFINITY { 0.0 } else { v })]);
            k -= 1;
        }
        thin2(&pts, eps).into_iter().map(|[z, r]| [z, r + eps]).collect()
    }
}

/// `isLatheTool(tool)`: a turning or grooving tool.
pub fn is_lathe_tool(tool: &Value) -> bool {
    kind_lathe(jv::s(tool, "kind"))
}
