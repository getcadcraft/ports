//! cam-multiaxis.js (0.17.0): `RadialDropper` and `radialDrop`: the exact drop of a ball on a triangle mesh along a direction
//! that turns about an axis parallel to X (the rotary operation's cutter). The operations `opFive` and `opRotary` need the
//! operation context and are not ported here.

use crate::js;

/// `class RadialDropper`: the ball of radius `rb` dropped along a direction that turns about the axis through (ay, az).
pub struct RadialDropper {
    p: Vec<f64>,
    idx: Vec<u32>,
    ay: f64,
    az: f64,
    rb: f64,
    x0: f64,
    x1: f64,
    bw: f64,
    nb: usize,
    bins: Vec<Vec<usize>>,
    theta: Option<f64>,
    y: Vec<f64>,
    z: Vec<f64>,
}

fn g(v: &[f64], k: usize) -> f64 {
    v.get(k).copied().unwrap_or(f64::NAN)
}

impl RadialDropper {
    /// `new RadialDropper(mesh, ay, az, Rb)`; `positions` is flat xyz, `indices` triples.
    pub fn new(positions: &[f64], indices: &[u32], ay: f64, az: f64, rb: f64) -> RadialDropper {
        let nt = indices.len() / 3;
        let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
        for tri in positions.chunks_exact(3) {
            if tri[0] < x0 {
                x0 = tri[0];
            }
            if tri[0] > x1 {
                x1 = tri[0];
            }
        }
        let bw = js::max(js::max(rb, (x1 - x0) / 400.0), 1e-6);
        let nb = js::max(1.0, ((x1 - x0) / bw).ceil()) as usize;
        let mut bins: Vec<Vec<usize>> = vec![Vec::new(); nb];
        for k in 0..nt {
            let xs: Vec<f64> = (0..3).map(|e| g(positions, indices.get(k * 3 + e).copied().unwrap_or(0) as usize * 3)).collect();
            let lo = js::min(js::min(g(&xs, 0), g(&xs, 1)), g(&xs, 2)) - rb;
            let hi = js::max(js::max(g(&xs, 0), g(&xs, 1)), g(&xs, 2)) + rb;
            let i0 = js::max(0.0, ((lo - x0) / bw).floor());
            let i1 = js::min(nb as f64 - 1.0, ((hi - x0) / bw).floor());
            if i0.is_nan() || i1.is_nan() {
                continue;
            }
            let mut i = i0 as usize;
            while (i as f64) <= i1 {
                if let Some(b) = bins.get_mut(i) {
                    b.push(k);
                }
                i += 1;
            }
        }
        let nv = positions.len() / 3;
        RadialDropper {
            p: positions.to_vec(),
            idx: indices.to_vec(),
            ay,
            az,
            rb,
            x0,
            x1,
            bw,
            nb,
            bins,
            theta: None,
            y: vec![0.0; nv],
            z: vec![0.0; nv],
        }
    }

    /// `turn(theta)`: turn the vertices so the tool direction for angle θ (radians) is +Z'.
    fn turn(&mut self, theta: f64) {
        if self.theta == Some(theta) {
            return;
        }
        let (c, s) = (js::cos(theta), js::sin(theta));
        for (k, v) in self.p.chunks_exact(3).enumerate() {
            let (y, z) = (v[1] - self.ay, v[2] - self.az);
            if let Some(t) = self.y.get_mut(k) {
                *t = y * c + z * s;
            }
            if let Some(t) = self.z.get_mut(k) {
                *t = -y * s + z * c;
            }
        }
        self.theta = Some(theta);
    }

    /// `drop(x, theta)`: the distance of the ball's centre from the axis (`-inf`: nothing there).
    pub fn drop(&mut self, x: f64, theta: f64) -> f64 {
        self.turn(theta);
        let rb = self.rb;
        if x < self.x0 - rb || x > self.x1 + rb {
            return f64::NEG_INFINITY;
        }
        let bi = js::max(0.0, js::min(self.nb as f64 - 1.0, ((x - self.x0) / self.bw).floor())) as usize;
        let mut best = f64::NEG_INFINITY;
        let r2 = rb * rb;
        let Some(bin) = self.bins.get(bi) else { return best };
        for &k in bin {
            let ix = |e: usize| self.idx.get(k * 3 + e).copied().unwrap_or(0) as usize;
            let (ia, ib, ic) = (ix(0), ix(1), ix(2));
            let (ax, ay, az) = (g(&self.p, ia * 3) - x, g(&self.y, ia), g(&self.z, ia));
            let (bx, by, bz) = (g(&self.p, ib * 3) - x, g(&self.y, ib), g(&self.z, ib));
            let (cx, cy, cz) = (g(&self.p, ic * 3) - x, g(&self.y, ic), g(&self.z, ic));
            let mn = |a: f64, b: f64, c: f64| js::min(js::min(a, b), c);
            let mx = |a: f64, b: f64, c: f64| js::max(js::max(a, b), c);
            if mn(ay, by, cy) > rb || mx(ay, by, cy) < -rb || mn(ax, bx, cx) > rb || mx(ax, bx, cx) < -rb {
                continue;
            }
            if mx(az, bz, cz) + rb <= best {
                continue;
            }
            for (px, py, pz) in [(ax, ay, az), (bx, by, bz), (cx, cy, cz)] {
                let d2 = px * px + py * py;
                if d2 <= r2 {
                    let v = pz + js::sqrt(r2 - d2);
                    if v > best {
                        best = v;
                    }
                }
            }
            // edges: the centre (0, 0, s) at distance Rb from the edge's line, the larger s, foot on the edge
            for e in 0..3 {
                let (px, py, pz) = [(ax, ay, az), (bx, by, bz), (cx, cy, cz)][e];
                let (qx, qy, qz) = [(bx, by, bz), (cx, cy, cz), (ax, ay, az)][e];
                let (dx, dy, dz) = (qx - px, qy - py, qz - pz);
                let l2 = dx * dx + dy * dy + dz * dz;
                if l2 < 1e-24 {
                    continue;
                }
                let a = 1.0 - (dz * dz) / l2;
                if a < 1e-12 {
                    continue;
                }
                let ee = -px * dx - py * dy;
                let b = -2.0 * ee * dz / l2;
                let c = px * px + py * py - (ee * ee) / l2 - r2;
                let disc = b * b - 4.0 * a * c;
                if disc < 0.0 {
                    continue;
                }
                let q = (-b + js::sqrt(disc)) / (2.0 * a);
                let uu = (ee + q * dz) / l2;
                if !(0.0..=1.0).contains(&uu) {
                    continue;
                }
                let v = pz + q;
                if v > best {
                    best = v;
                }
            }
            // facet
            let (ux, uy, uz) = (bx - ax, by - ay, bz - az);
            let (vx, vy, vz) = (cx - ax, cy - ay, cz - az);
            let (mut nx, mut ny, mut nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
            let nl = js::sqrt(nx * nx + ny * ny + nz * nz);
            if nl < 1e-18 {
                continue;
            }
            nx /= nl;
            ny /= nl;
            nz /= nl;
            if nz < 0.0 {
                nx = -nx;
                ny = -ny;
                nz = -nz;
            }
            if nz < 1e-9 {
                continue;
            }
            let (fx, fy) = (-rb * nx, -rb * ny);
            let den = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy);
            if den.abs() < 1e-18 {
                continue;
            }
            let l1 = ((by - cy) * (fx - cx) + (cx - bx) * (fy - cy)) / den;
            let l2b = ((cy - ay) * (fx - cx) + (ax - cx) * (fy - cy)) / den;
            let l3 = 1.0 - l1 - l2b;
            if l1 < 0.0 || l2b < 0.0 || l3 < 0.0 {
                continue;
            }
            let v = l1 * az + l2b * bz + l3 * cz + rb * nz;
            if v > best {
                best = v;
            }
        }
        best
    }
}

/// `radialDrop(mesh, ay, az, Rb, x, theta)`: one call: the centre's distance from the axis for a ball of radius `rb` at x, turn
/// angle θ (radians).
pub fn radial_drop(positions: &[f64], indices: &[u32], ay: f64, az: f64, rb: f64, x: f64, theta: f64) -> f64 {
    RadialDropper::new(positions, indices, ay, az, rb).drop(x, theta)
}
