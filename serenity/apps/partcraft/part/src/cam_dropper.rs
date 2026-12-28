//! The mesh-based `Dropper` class of cam-finish.js (0.17.0): the height of the tool tip over the model at any point, by the
//! samples of the model's top surface on a grid of cell R/8, then the facets and edges round the best contact exactly.

use crate::cam_finish::{CutDropper, grown_tool};
use crate::cam_model::Model;
use crate::cam_tools::{ToolProfile, profile};
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::rc::Rc;

const DEG: f64 = std::f64::consts::PI / 180.0;

/// `new Dropper(model, tool, {leave, floor, slope, whole})`.
pub struct Dropper {
    pub model: Rc<Model>,
    pub leave: f64,
    pub floor: f64,
    pub whole: bool,
    /// two-sided jobs: just off the part, round its side
    pub skirt: bool,
    prof: ToolProfile,
    pub r: f64,
    rc: f64,
    a: f64,
    s_min: f64,
    s_max: f64,
    c: f64,
    x0: f64,
    y0: f64,
    nx: usize,
    ny: usize,
    h: Vec<f32>,
}

/// The options of the constructor.
pub struct DropOpts {
    pub leave: f64,
    pub floor: f64,
    pub slope: [f64; 2],
    pub whole: bool,
}
impl Default for DropOpts {
    fn default() -> Self {
        DropOpts { leave: 0.0, floor: f64::NEG_INFINITY, slope: [0.0, 90.0], whole: false }
    }
}

impl Dropper {
    pub fn new(model: &Rc<Model>, tool: &Value, o: &DropOpts) -> Result<Dropper, String> {
        if !["ball", "bull", "flat"].contains(&jv::s(tool, "kind")) {
            return Err(t("mfg.finish.tool", &[]));
        }
        let g = grown_tool(tool, o.leave);
        let prof = profile(&g);
        let r = prof.r;
        let rc = match jv::s(&g, "kind") {
            "ball" => r,
            "bull" => jv::n(&g, "cornerR"),
            _ => 0.0,
        };
        let a = r - rc;
        let s_min = js::tan(o.slope[0] * DEG) - 1e-9;
        let s_max = if o.slope[1] >= 90.0 { f64::INFINITY } else { js::tan(o.slope[1] * DEG) + 1e-9 };
        let (bmin, bmax) = (model.box_min, model.box_max);
        let mut c = js::max(0.02, r / 8.0);
        let (w, hh) = (bmax[0] - bmin[0], bmax[1] - bmin[1]);
        while (w / c + 1.0) * (hh / c + 1.0) > 3e6 {
            c *= 1.25;
        }
        let nxf = js::max(1.0, (w / c).ceil());
        let nyf = js::max(1.0, (hh / c).ceil());
        if !(nxf * nyf < 1e8) {
            return Err("Invalid typed array length".to_string());
        }
        let (nx, ny) = (nxf as usize, nyf as usize);
        let mut h = vec![0f32; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                h[j * nx + i] = model.height_at(bmin[0] + (i as f64 + 0.5) * c, bmin[1] + (j as f64 + 0.5) * c) as f32;
            }
        }
        Ok(Dropper {
            model: Rc::clone(model),
            leave: o.leave,
            floor: o.floor,
            whole: o.whole,
            skirt: false,
            prof,
            r,
            rc,
            a,
            s_min,
            s_max,
            c,
            x0: bmin[0],
            y0: bmin[1],
            nx,
            ny,
            h,
        })
    }

    fn hv(&self, k: usize) -> f64 {
        self.h.get(k).map_or(f64::NAN, |v| f64::from(*v))
    }

    /// `near(x, y)`: is any of the model within the tool's radius of (x, y)?
    pub fn near(&self, x: f64, y: f64) -> bool {
        let (r, c) = (self.r, self.c);
        let j0 = js::max(0.0, ((y - r - self.y0) / c).floor());
        let j1 = js::min(self.ny as f64 - 1.0, ((y + r - self.y0) / c).floor());
        let i0 = js::max(0.0, ((x - r - self.x0) / c).floor());
        let i1 = js::min(self.nx as f64 - 1.0, ((x + r - self.x0) / c).floor());
        if j0.is_nan() || j1.is_nan() || i0.is_nan() || i1.is_nan() {
            return false;
        }
        let mut j = j0;
        while j <= j1 {
            let mut i = i0;
            while i <= i1 {
                let k = j as usize * self.nx + i as usize;
                if self.hv(k) > f64::NEG_INFINITY && js::hypot2(self.x0 + (i + 0.5) * c - x, self.y0 + (j + 0.5) * c - y) <= r {
                    return true;
                }
                i += 1.0;
            }
            j += 1.0;
        }
        false
    }

    /// `faceContact(x, y, tr)`: the height at which the cutter over (x, y) touches triangle `tr` inside it (not on an
    /// edge); -Infinity when it does not.
    pub fn face_contact(&self, x: f64, y: f64, tr: usize) -> f64 {
        let (ii, pp) = (&self.model.mesh.indices, &self.model.mesh.positions);
        let ix = |k: usize| ii.get(tr * 3 + k).map_or(0, |v| *v as usize) * 3;
        let p = |k: usize| pp.get(k).copied().unwrap_or(f64::NAN);
        let (a, b, c) = (ix(0), ix(1), ix(2));
        let (x1, y1, z1) = (p(a), p(a + 1), p(a + 2));
        let (ux, uy, uz) = (p(b) - x1, p(b + 1) - y1, p(b + 2) - z1);
        let (vx, vy, vz) = (p(c) - x1, p(c + 1) - y1, p(c + 2) - z1);
        let d = ux * vy - vx * uy;
        if d.abs() < 1e-12 {
            return f64::NEG_INFINITY;
        }
        let gx = (uz * vy - vz * uy) / d;
        let gy = (vz * ux - uz * vx) / d;
        let s = js::hypot2(gx, gy);
        if !(s > 1e-9) {
            return f64::NEG_INFINITY;
        }
        let rho = self.a + (self.rc * s) / js::sqrt(1.0 + s * s);
        let px = x + (rho * gx) / s - x1;
        let py = y + (rho * gy) / s - y1;
        let l2 = (px * vy - vx * py) / d;
        let l3 = (ux * py - px * uy) / d;
        if l2 < -1e-9 || l3 < -1e-9 || l2 + l3 > 1.0 + 1e-9 {
            return f64::NEG_INFINITY;
        }
        z1 + gx * px + gy * py - self.prof.h(js::min(rho, self.r))
    }
}

impl CutDropper for Dropper {
    fn r(&self) -> f64 {
        self.r
    }
    /// `ok(x, y)`: is there model surface under (x, y) with a slope inside the asked range?
    fn ok(&self, x: f64, y: f64) -> bool {
        let Some((_, gx, gy)) = self.model.top_plane(x, y) else { return self.skirt && self.near(x, y) };
        let s = js::hypot2(gx, gy);
        s >= self.s_min && s <= self.s_max
    }
    /// `tip(x, y)`: tool-tip height at (x, y) (-Infinity when no model is within reach).
    fn tip(&self, x: f64, y: f64) -> f64 {
        let (r, c, prof, model) = (self.r, self.c, &self.prof, &self.model);
        let mut best = model.height_at(x, y);
        let (mut qx, mut qy) = (x, y);
        let i0 = js::max(0.0, ((x - r - self.x0) / c).floor());
        let i1 = js::min(self.nx as f64 - 1.0, ((x + r - self.x0) / c).floor());
        let j0 = js::max(0.0, ((y - r - self.y0) / c).floor());
        let j1 = js::min(self.ny as f64 - 1.0, ((y + r - self.y0) / c).floor());
        if !(i0.is_nan() || i1.is_nan() || j0.is_nan() || j1.is_nan()) {
            let mut j = j0;
            while j <= j1 {
                let dy = self.y0 + (j + 0.5) * c - y;
                let mut i = i0;
                while i <= i1 {
                    let hh = self.hv(j as usize * self.nx + i as usize);
                    if hh != f64::NEG_INFINITY {
                        let dx = self.x0 + (i + 0.5) * c - x;
                        let rho = js::hypot2(dx, dy);
                        if rho <= r {
                            let v = hh - prof.h(rho);
                            if v > best {
                                best = v;
                                qx = x + dx;
                                qy = y + dy;
                            }
                        }
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
        }
        let bare = best == f64::NEG_INFINITY;
        if bare && !self.skirt && !self.whole {
            return f64::NEG_INFINITY;
        }
        for _ in 0..6 {
            let Some((_, gx, gy)) = model.top_plane(qx, qy) else { break };
            let s = js::hypot2(gx, gy);
            let (mut rx, mut ry) = (x, y);
            if s > 1e-9 {
                let rho = self.a + (self.rc * s) / js::sqrt(1.0 + s * s);
                rx = x + (rho * gx) / s;
                ry = y + (rho * gy) / s;
            }
            let rho = js::hypot2(rx - x, ry - y);
            let hq = model.height_at(rx, ry);
            if hq == f64::NEG_INFINITY || rho > r + 1e-9 {
                break;
            }
            let v = hq - prof.h(js::min(rho, r));
            if v > best + 1e-12 {
                best = v;
                qx = rx;
                qy = ry;
            } else {
                break;
            }
        }
        let r_n = if bare || self.whole { r } else { 3.0 * c };
        let (ii, p3) = (&model.mesh.indices, &model.mesh.positions);
        let pz = |k: usize| p3.get(k).copied().unwrap_or(f64::NAN);
        let (cx, cy) = if self.whole { (x, y) } else { (qx, qy) };
        for tr in model.triangles_in(cx - r_n, cy - r_n, cx + r_n, cy + r_n) {
            let ix = |k: usize| ii.get(tr * 3 + k).map_or(0, |v| *v as usize) * 3;
            if self.whole {
                if js::max(js::max(pz(ix(0) + 2), pz(ix(1) + 2)), pz(ix(2) + 2)) <= best {
                    continue;
                }
                best = js::max(best, self.face_contact(x, y, tr));
            }
            for e in 0..3 {
                let (a, b) = (ix(e), ix((e + 1) % 3));
                let (ax, ay, az) = (pz(a), pz(a + 1), pz(a + 2));
                let (bx, by, bz) = (pz(b) - ax, pz(b + 1) - ay, pz(b + 2) - az);
                let l2 = bx * bx + by * by;
                let un = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((x - ax) * bx + (y - ay) * by) / l2)) } else { 0.0 };
                let near = js::hypot2(ax + bx * un - x, ay + by * un - y);
                if near > r + 1e-9 || js::max(az, az + bz) - prof.h(js::min(near, r)) <= best {
                    continue;
                }
                let f = |u: f64| {
                    let rho = js::hypot2(ax + bx * u - x, ay + by * u - y);
                    az + bz * u - if rho <= r { prof.h(rho) } else { prof.h(r) + 1e6 * (rho - r) }
                };
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..44 {
                    let m1 = lo + (hi - lo) / 3.0;
                    let m2 = hi - (hi - lo) / 3.0;
                    if f(m1) < f(m2) {
                        lo = m1;
                    } else {
                        hi = m2;
                    }
                }
                for u in [(lo + hi) / 2.0, 0.0, 1.0] {
                    let rho = js::hypot2(ax + bx * u - x, ay + by * u - y);
                    if rho > r + 1e-9 {
                        continue;
                    }
                    let v = az + bz * u - prof.h(js::min(rho, r));
                    if v > best {
                        best = v;
                    }
                }
            }
        }
        js::max(best + self.leave, self.floor)
    }
}
