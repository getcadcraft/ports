//! similar-solids.js (0.13 MW.110) — Select similar solids: measuring a solid's triangles and comparing the figures.
//! Pure; nothing changes in the model.

use crate::vec::P3;
use std::collections::HashMap;

pub type Tri = [P3; 3];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Eigenvalues of a symmetric 3 x 3 matrix (Jacobi sweeps), largest first.
pub fn eigen_sym3(s: [[f64; 3]; 3]) -> [f64; 3] {
    let mut a = s;
    for _ in 0..50 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        let dg = a[0][0].abs() + a[1][1].abs() + a[2][2].abs();
        if off <= 1e-300 || off < dg * 1e-17 {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            // Math.sign(th || 1): zero and NaN count as 1
            let sg = if th == 0.0 || th.is_nan() || th > 0.0 { 1.0 } else { -1.0 };
            let t = sg / (th.abs() + (th * th + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let sn = t * c;
            for row in a.iter_mut() {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - sn * akq;
                row[q] = sn * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - sn * aqk;
                a[q][k] = sn * apk + c * aqk;
            }
        }
    }
    let mut d = [a[0][0], a[1][1], a[2][2]];
    d.sort_by(|x, y| y.total_cmp(x));
    d
}

/// What `measureTris` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    pub volume: f64,
    pub area: f64,
    pub sizes: [f64; 3],
    pub bbox: [f64; 3],
    pub longest: f64,
}

/// `measureTris(tris)`: None for no triangles or no volume.
pub fn measure_tris(tris: &[Tri]) -> Option<Measure> {
    let o = tris.first()?[0];
    let (mut vol, mut area) = (0.0, 0.0);
    let mut cen = [0.0; 3];
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut parts: Vec<(f64, P3, P3, P3)> = Vec::new();
    for t in tris {
        let (a, b, c) = (sub(t[0], o), sub(t[1], o), sub(t[2], o));
        for p in t {
            for k in 0..3 {
                if p[k] < lo[k] {
                    lo[k] = p[k];
                }
                if p[k] > hi[k] {
                    hi[k] = p[k];
                }
            }
        }
        vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let (u, v) = (sub(b, a), sub(c, a));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let ar = 0.5 * crate::js::hypot3(n[0], n[1], n[2]);
        if !(ar > 0.0) {
            continue;
        }
        area += ar;
        for k in 0..3 {
            cen[k] += ar * (a[k] + b[k] + c[k]) / 3.0;
        }
        parts.push((ar, a, b, c));
    }
    let vol = vol.abs();
    if !(area > 0.0) || !(vol > 1e-18 * area * area.sqrt()) {
        return None;
    }
    for c in cen.iter_mut() {
        *c /= area;
    }
    let mut cm = [[0.0; 3]; 3];
    for (ar, a0, b0, c0) in &parts {
        let (a, b, c) = (sub(*a0, cen), sub(*b0, cen), sub(*c0, cen));
        let s = [a[0] + b[0] + c[0], a[1] + b[1] + c[1], a[2] + b[2] + c[2]];
        for i in 0..3 {
            for j in 0..3 {
                cm[i][j] += ar / 12.0 * (a[i] * a[j] + b[i] * b[j] + c[i] * c[j] + s[i] * s[j]);
            }
        }
    }
    for row in cm.iter_mut() {
        for x in row.iter_mut() {
            *x /= area;
        }
    }
    let e = eigen_sym3(cm);
    let sizes = [e[0].max(0.0).sqrt(), e[1].max(0.0).sqrt(), e[2].max(0.0).sqrt()];
    let bbox = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    Some(Measure { volume: vol, area, sizes, bbox, longest: bbox[0].max(bbox[1]).max(bbox[2]) })
}

/// `alike(a, b, tolPct)`: volume (by cube root), area (by square root) and the three sizes each agree within tolPct
/// percent of the larger of the two. A missing measure is never alike; a tolerance that is not a number counts as 0.
pub fn alike(a: Option<&Measure>, b: Option<&Measure>, tol_pct: f64) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return false };
    let tol = if tol_pct.is_nan() { 0.0 } else { tol_pct }.max(0.0) / 100.0;
    let near = |x: f64, y: f64| {
        let m = x.abs().max(y.abs());
        m == 0.0 || (x - y).abs() <= tol * m + m * 1e-12
    };
    near(a.volume.cbrt(), b.volume.cbrt()) && near(a.area.sqrt(), b.area.sqrt()) && (0..3).all(|k| near(a.sizes[k], b.sizes[k]))
}

/// An item of the model: an id and its measure (None = no solid).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: f64,
    pub m: Option<Measure>,
}

/// `findAlike(seeds, all, tolPct)`: ids in `all` alike any seed; the seeds themselves are included.
pub fn find_alike(seeds: &[Item], all: &[Item], tol_pct: f64) -> Vec<f64> {
    let s: Vec<&Item> = seeds.iter().filter(|s| s.m.is_some()).collect();
    all.iter()
        .filter(|x| x.m.is_some() && (s.iter().any(|q| q.id == x.id) || s.iter().any(|q| alike(q.m.as_ref(), x.m.as_ref(), tol_pct))))
        .map(|x| x.id)
        .collect()
}

/// `findBySize(all, {by, min, max})`: ids whose figure (`volume`, or `longest` side) is within min..max (a missing limit is open).
pub fn find_by_size(all: &[Item], by: &str, min: Option<f64>, max: Option<f64>) -> Vec<f64> {
    all.iter()
        .filter_map(|x| {
            let m = x.m.as_ref()?;
            let v = if by == "longest" { m.longest } else { m.volume };
            (min.is_none_or(|lo| v >= lo) && max.is_none_or(|hi| v <= hi)).then_some(x.id)
        })
        .collect()
}

/// `scaleKey(defId, m)`: the cache key: definition id and the three scale factors of the placement matrix.
pub fn scale_key(def_id: &str, m: &[f64; 16]) -> String {
    let r = |x: f64| crate::js::round(x * 1e9) / 1e9;
    let h = |a: f64, b: f64, c: f64| crate::js::num_str(r(crate::js::hypot3(a, b, c)));
    format!("{def_id}|{},{},{}", h(m[0], m[1], m[2]), h(m[4], m[5], m[6]), h(m[8], m[9], m[10]))
}

/// `makeMeasurer()`: the shape figures cached by key, so a definition placed 5000 times is measured once.
#[derive(Default)]
pub struct Measurer {
    cache: HashMap<String, Option<Measure>>,
    pub calls: u32,
}
impl Measurer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn measure(&mut self, key: &str, tris: impl FnOnce() -> Vec<Tri>) -> Option<Measure> {
        if !self.cache.contains_key(key) {
            self.calls += 1;
            self.cache.insert(key.to_string(), measure_tris(&tris()));
        }
        self.cache.get(key).cloned().flatten()
    }
    /// `withBox`: the figures with this placement's own box (`own` caches it per placement).
    pub fn with_box(&mut self, key: &str, own: &mut Option<Option<([f64; 3], f64)>>, tris: impl Fn() -> Vec<Tri>) -> Option<Measure> {
        let m = self.measure(key, &tris)?;
        if own.is_none() {
            *own = Some(measure_tris(&tris()).map(|x| (x.bbox, x.longest)));
        }
        let (b, l) = (*own)??;
        Some(Measure { bbox: b, longest: l, ..m })
    }
}
