//! `grow/rand.js`, `grow/blades.js`, `grow/branching.js`, `grow/fur.js`, `grow/fur-grown.js` and `grow/grow-mesh.js`
//! (0.16.0) — plants, blades of grass and fur grown from small recipes. Pure logic, no DOM. The seeded numbers are the
//! JavaScript's sfc32 so a recipe and a seed give the same plant here as there. Recipes are untrusted JSON
//! (`serde_json::Value`) vetted by `clean_plant`, `clean_blades` and `clean_fur`, as the JavaScript does.
//!
//! Not ported: the per-definition cache of `furOf` (a WeakMap keyed on definition revisions; `fur_of` grows afresh).

use crate::js;
use crate::jsmath::JsMath;
use crate::mesh_ws::{Mesh, MeshArrays};
use serde_json::{Value, json};
use std::collections::HashMap;

type V3 = [f64; 3];

// ---------------------------------------------------------------------------------------------------- rand.js

/// `rng(seed)`: sfc32, warmed up twelve draws. `next()` is the closure the JavaScript returns.
pub struct Rng {
    a: u32,
    b: u32,
    c: u32,
    d: u32,
}
impl Rng {
    pub fn new(seed: u32) -> Rng {
        let mut r = Rng { a: 0x9e37_79b9 ^ seed, b: 0x243f_6a88, c: 0xb7e1_5162, d: seed };
        for _ in 0..12 {
            r.next();
        }
        r
    }
    pub fn next(&mut self) -> f64 {
        let mut t = self.a.wrapping_add(self.b);
        self.a = self.b ^ (self.b >> 9);
        self.b = self.c.wrapping_add(self.c << 3);
        self.c = (self.c << 21) | (self.c >> 11);
        self.d = self.d.wrapping_add(1);
        t = t.wrapping_add(self.d);
        self.c = self.c.wrapping_add(t);
        f64::from(t) / 4_294_967_296.0
    }
}
/// `rng(seed)` for a JavaScript number seed (`seed >>> 0`).
pub fn rng(seed: f64) -> Rng {
    Rng::new(to_u32(seed))
}
/// `x >>> 0`.
fn to_u32(x: f64) -> u32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0)) as u32
}

/// `Faces`: faces gathered into the arrays `Mesh::from_arrays` takes.
pub struct Faces {
    pub paints: Vec<String>,
    pub p: Vec<f64>,
    pub f: Vec<Vec<usize>>,
    pub m: Vec<i32>,
}
/// What `Faces.arrays()` returns (the JavaScript's `{nv, nf, p, fc, fi, fm, paints, triangles}`).
#[derive(Clone, Debug)]
pub struct FaceArrays {
    pub nv: usize,
    pub nf: usize,
    pub p: Vec<f64>,
    pub fc: Vec<i32>,
    pub fi: Vec<i32>,
    pub fm: Vec<i32>,
    pub paints: Vec<String>,
    pub triangles: usize,
}
impl FaceArrays {
    /// The shape `Mesh::from_arrays` takes.
    pub fn mesh_arrays(&self) -> MeshArrays {
        MeshArrays {
            nv: self.nv,
            nf: self.nf,
            p: self.p.clone(),
            fc: self.fc.clone(),
            fi: self.fi.clone(),
            fm: self.fm.clone(),
            ff: vec![],
            vf: vec![],
            hf: vec![],
            paints: self.paints.clone(),
            attrs: vec![],
        }
    }
    /// `Mesh.fromArrays(this)`; an empty mesh when there is no face.
    pub fn to_mesh(&self) -> Mesh {
        if self.nf == 0 {
            return Mesh::new();
        }
        Mesh::from_arrays(&self.mesh_arrays()).unwrap_or_else(|_| Mesh::new())
    }
}
impl Faces {
    pub fn new(paints: Vec<String>) -> Faces {
        Faces { paints, p: vec![], f: vec![], m: vec![] }
    }
    pub fn point(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.p.extend_from_slice(&[x, y, z]);
        self.p.len() / 3 - 1
    }
    pub fn point_v(&mut self, p: V3) -> usize {
        self.point(p[0], p[1], p[2])
    }
    pub fn face(&mut self, vs: Vec<usize>, paint: i32) {
        self.f.push(vs);
        self.m.push(paint);
    }
    /// A leaf or blade seen from both sides: its faces, and the same faces turned over on points of their own `t` metres
    /// behind them (`normal`: the unit way the fronts look).
    pub fn sheet(&mut self, faces: &[Vec<usize>], paint: i32, normal: V3, t: f64) {
        let mut back: HashMap<usize, usize> = HashMap::new();
        for f in faces {
            self.face(f.clone(), paint);
            let mut turned = Vec::with_capacity(f.len());
            for &v in f {
                let id = match back.get(&v) {
                    Some(&id) => id,
                    None => {
                        let g = |k: usize| self.p.get(v * 3 + k).copied().unwrap_or(0.0);
                        let (x, y, z) = (g(0) - normal[0] * t, g(1) - normal[1] * t, g(2) - normal[2] * t);
                        let id = self.point(x, y, z);
                        back.insert(v, id);
                        id
                    }
                };
                turned.push(id);
            }
            turned.reverse();
            self.face(turned, paint);
        }
    }
    pub fn arrays(&self) -> FaceArrays {
        let np = self.p.len() / 3;
        let mut map = vec![-1i32; np];
        let (mut nv, mut nc) = (0usize, 0usize);
        for f in &self.f {
            nc += f.len();
            for &v in f {
                if let Some(m) = map.get_mut(v) {
                    if *m < 0 {
                        *m = nv as i32;
                        nv += 1;
                    }
                }
            }
        }
        let mut p = vec![0.0; nv * 3];
        for v in 0..np {
            let m = map[v];
            if m >= 0 {
                for k in 0..3 {
                    p[m as usize * 3 + k] = self.p[v * 3 + k];
                }
            }
        }
        let mut fc = Vec::with_capacity(self.f.len());
        let mut fi = Vec::with_capacity(nc);
        let mut triangles = 0usize;
        for f in &self.f {
            fc.push(f.len() as i32);
            triangles += f.len().saturating_sub(2);
            for &v in f {
                fi.push(map.get(v).copied().unwrap_or(-1));
            }
        }
        FaceArrays { nv, nf: self.f.len(), p, fc, fi, fm: self.m.clone(), paints: self.paints.clone(), triangles }
    }
}

// ----------------------------------------------------------------------------------------------- shared helpers

fn num(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    match v.and_then(Value::as_f64) {
        Some(x) if x.is_finite() => hi.min(lo.max(x)),
        _ => d,
    }
}
fn hex_or(v: Option<&Value>, d: &str) -> String {
    match v.and_then(Value::as_str) {
        Some(s) if is_hex6(s) => s.to_lowercase(),
        _ => d.to_string(),
    }
}
/// `/^#[0-9a-f]{6}$/i`.
pub fn is_hex6(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit())
}
fn v3_of(v: Option<&Value>, lim: f64) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut o = [0.0; 3];
    for (k, x) in a.iter().enumerate() {
        let f = x.as_f64()?;
        if !f.is_finite() || f.abs() > lim {
            return None;
        }
        o[k] = f;
    }
    Some(o)
}
fn hyp(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}

// ---------------------------------------------------------------------------------------------------- blades.js

pub const BLADE_PRESETS: [&str; 3] = ["lawn", "meadow", "reeds"];
/// `BLADE_PRESETS[name]`: density, height, width, bend, clump, colour.
pub fn blade_preset(name: &str) -> Option<(f64, f64, f64, f64, f64, &'static str)> {
    match name {
        "lawn" => Some((150.0, 0.12, 0.012, 0.45, 0.25, "#4f8f3a")),
        "meadow" => Some((90.0, 0.45, 0.014, 0.65, 0.55, "#6f9a3c")),
        "reeds" => Some((40.0, 1.4, 0.03, 0.2, 0.7, "#8a9a4a")),
        _ => None,
    }
}
/// `DENSITIES`.
pub fn density_factor(name: &str) -> Option<f64> {
    match name {
        "low" => Some(0.4),
        "medium" => Some(1.0),
        "high" => Some(2.5),
        _ => None,
    }
}
pub const BLADE_SEED_MAX: f64 = 2_147_483_647.0;
pub const BLADE_COUNT_MAX: usize = 200_000;
pub const BLADE_TRIS_MAX: usize = 60_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Blades {
    pub preset: String,
    pub seed: f64,
    pub density: f64,
    pub height: f64,
    pub width: f64,
    pub bend: f64,
    pub clump: f64,
    pub colour: String,
    pub tris: Vec<f64>,
}
impl Blades {
    pub fn to_json(&self) -> Value {
        json!({"kind":"blades","preset":self.preset,"seed":self.seed,"density":self.density,"height":self.height,"width":self.width,
            "bend":self.bend,"clump":self.clump,"colour":self.colour,"tris":self.tris})
    }
}

/// `newBlades(preset, seed, tris)`.
pub fn new_blades(preset: &str, seed: f64, tris: Vec<f64>) -> Blades {
    let (p, d) = match blade_preset(preset) {
        Some(d) => (preset, d),
        None => ("lawn", (150.0, 0.12, 0.012, 0.45, 0.25, "#4f8f3a")),
    };
    Blades { preset: p.into(), seed, density: d.0, height: d.1, width: d.2, bend: d.3, clump: d.4, colour: d.5.into(), tris }
}

/// `cleanBlades(x)`: null (None) when unusable.
pub fn clean_blades(x: &Value) -> Option<Blades> {
    let o = x.as_object()?;
    if o.get("kind").and_then(Value::as_str) != Some("blades") {
        return None;
    }
    let all = o.get("tris")?.as_array()?;
    let preset = match o.get("preset").and_then(Value::as_str) {
        Some(p) if blade_preset(p).is_some() => p,
        _ => "lawn",
    };
    let d = blade_preset(preset)?;
    let n = BLADE_TRIS_MAX.min(all.len() / 9) * 9;
    let mut tris = Vec::with_capacity(n);
    for v in &all[..n] {
        match v.as_f64() {
            Some(f) if f.is_finite() && f.abs() <= 1e7 => tris.push(f),
            _ => return None,
        }
    }
    if n == 0 {
        return None;
    }
    Some(Blades {
        preset: preset.into(),
        seed: js::round(num(o.get("seed"), 0.0, BLADE_SEED_MAX, 1.0)),
        density: num(o.get("density"), 0.1, 5000.0, d.0),
        height: num(o.get("height"), 0.005, 6.0, d.1),
        width: num(o.get("width"), 0.0005, 0.3, d.2),
        bend: num(o.get("bend"), 0.0, 1.0, d.3),
        clump: num(o.get("clump"), 0.0, 1.0, d.4),
        colour: hex_or(o.get("colour"), d.5),
        tris,
    })
}

/// `shade(c, k)` of blades.js: each channel of `#rrggbb` times k, rounded and clamped to 255.
pub fn shade(c: &str, k: f64) -> String {
    let mut s = String::from("#");
    for i in [1usize, 3, 5] {
        let part = c.get(i..i + 2).unwrap_or("");
        let v = i64::from_str_radix(part, 16).map(|v| v as f64).unwrap_or(f64::NAN);
        let r = js::round(255.0f64.min(v * k));
        if r.is_nan() {
            s.push_str("NaN");
        } else {
            s.push_str(&format!("{:02x}", r as i64));
        }
    }
    s
}

#[derive(Clone, Debug)]
pub struct BladesGrown {
    pub arrays: FaceArrays,
    pub blades: usize,
    pub wanted: f64,
    pub area: f64,
}
fn empty_arrays() -> FaceArrays {
    FaceArrays { nv: 0, nf: 0, p: vec![], fc: vec![], fi: vec![], fm: vec![], paints: vec![], triangles: 0 }
}

/// `growBlades(recipe)`.
pub fn grow_blades(recipe: &Value) -> BladesGrown {
    match clean_blades(recipe) {
        Some(s) => grow_blades_clean(&s),
        None => BladesGrown { arrays: empty_arrays(), blades: 0, wanted: 0.0, area: 0.0 },
    }
}

pub fn grow_blades_clean(s: &Blades) -> BladesGrown {
    let t = &s.tris;
    let nt = t.len() / 9;
    let mut r = rng(s.seed);
    let mut cdf = vec![0.0; nt];
    let mut nrm = vec![0.0; nt * 3];
    let mut area = 0.0;
    for i in 0..nt {
        let o = i * 9;
        let (ax, ay, az) = (t[o + 3] - t[o], t[o + 4] - t[o + 1], t[o + 5] - t[o + 2]);
        let (bx, by, bz) = (t[o + 6] - t[o], t[o + 7] - t[o + 1], t[o + 8] - t[o + 2]);
        let (cx, cy, cz) = (ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx);
        let l = js::hypot3(cx, cy, cz);
        area += l / 2.0;
        cdf[i] = area;
        if l > 0.0 {
            let up = if cz < -0.5 * l { -1.0 / l } else { 1.0 / l };
            nrm[i * 3] = cx * up;
            nrm[i * 3 + 1] = cy * up;
            nrm[i * 3 + 2] = cz * up;
        }
    }
    let wanted = js::round(area * s.density);
    let count = wanted.min(BLADE_COUNT_MAX as f64);
    let count_n = if count > 0.0 { count as usize } else { 0 };
    let on_surface = |r: &mut Rng| -> (V3, usize) {
        let u = r.next() * area;
        let (mut lo, mut hi) = (0usize, nt.saturating_sub(1));
        while lo < hi {
            let m = (lo + hi) >> 1;
            if cdf[m] < u {
                lo = m + 1;
            } else {
                hi = m;
            }
        }
        let o = lo * 9;
        let rr = r.next().sqrt();
        let sv = r.next();
        let (a, b, c) = (1.0 - rr, rr * (1.0 - sv), rr * sv);
        let p = [0usize, 1, 2].map(|k| a * t[o + k] + b * t[o + 3 + k] + c * t[o + 6 + k]);
        (p, lo)
    };
    let per_clump = 24.0;
    let spacing = (per_clump / s.density).sqrt();
    let cell = |v: f64| (v / spacing).floor() as i64;
    let mut cells: HashMap<(i64, i64, i64), Vec<V3>> = HashMap::new();
    if s.clump > 0.0 {
        let n = (count / per_clump).ceil() as usize;
        for _ in 0..n {
            let (p, _) = on_surface(&mut r);
            cells.entry((cell(p[0]), cell(p[1]), cell(p[2]))).or_default().push(p);
        }
    }
    let nearest = |p: V3| -> Option<V3> {
        let mut best = None;
        let mut bd = f64::INFINITY;
        let (x, y, z) = (cell(p[0]), cell(p[1]), cell(p[2]));
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    if let Some(l) = cells.get(&(x + i, y + j, z + k)) {
                        for c in l {
                            let d = (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) + (c[2] - p[2]).powi(2);
                            if d < bd {
                                bd = d;
                                best = Some(*c);
                            }
                        }
                    }
                }
            }
        }
        best
    };
    let mut out = Faces::new(vec![s.colour.clone(), shade(&s.colour, 0.78), shade(&s.colour, 1.22)]);
    for _ in 0..count_n {
        let (mut p, ti) = on_surface(&mut r);
        let n = [nrm[ti * 3], nrm[ti * 3 + 1], nrm[ti * 3 + 2]];
        if s.clump > 0.0 {
            if let Some(c) = nearest(p) {
                let d = [c[0] - p[0], c[1] - p[1], c[2] - p[2]];
                let out0 = d[0] * n[0] + d[1] * n[1] + d[2] * n[2];
                for k in 0..3 {
                    p[k] += (d[k] - n[k] * out0) * s.clump * 0.75;
                }
            }
        }
        let e = if n[2].abs() < 0.9 { [-n[1], n[0], 0.0] } else { [0.0, -n[2], n[1]] };
        let el = if hyp(e) == 0.0 { 1.0 } else { hyp(e) };
        let e1 = [e[0] / el, e[1] / el, e[2] / el];
        let e2 = [n[1] * e1[2] - n[2] * e1[1], n[2] * e1[0] - n[0] * e1[2], n[0] * e1[1] - n[1] * e1[0]];
        let a = r.next() * std::f64::consts::PI * 2.0;
        let (cs, sn) = (a.jcos(), a.jsin());
        let side = [0usize, 1, 2].map(|k| e1[k] * cs + e2[k] * sn);
        let fwd = [0usize, 1, 2].map(|k| e2[k] * cs - e1[k] * sn);
        let h = s.height * (0.65 + r.next() * 0.7);
        let lean = s.bend * (0.4 + r.next() * 1.2);
        let w = (s.width / 2.0) * (0.7 + r.next() * 0.6);
        let paint = (r.next() * 3.0).floor() as i32;
        let mut at = |f: f64, sd: f64| -> usize {
            let q = [0usize, 1, 2]
                .map(|k| p[k] + n[k] * h * f * (1.0 - 0.3 * 1.0f64.min(lean) * f) + fwd[k] * h * lean * f * f * 0.6 + side[k] * sd);
            out.point_v(q)
        };
        let r0 = [at(0.0, -w), at(0.0, w)];
        let r1 = [at(1.0 / 3.0, -w * 0.85), at(1.0 / 3.0, w * 0.85)];
        let r2 = [at(2.0 / 3.0, -w * 0.55), at(2.0 / 3.0, w * 0.55)];
        let tip = at(1.0, 0.0);
        let front = [side[1] * n[2] - side[2] * n[1], side[2] * n[0] - side[0] * n[2], side[0] * n[1] - side[1] * n[0]];
        out.sheet(
            &[vec![r0[0], r0[1], r1[1], r1[0]], vec![r1[0], r1[1], r2[1], r2[0]], vec![r2[0], r2[1], tip]],
            paint,
            front,
            0.003f64.min(0.0008f64.max(s.width * 0.08)),
        );
    }
    BladesGrown { arrays: out.arrays(), blades: count_n, wanted, area }
}

// ------------------------------------------------------------------------------------------------- branching.js

pub const PLANT_PRESETS: [&str; 5] = ["broadleaf", "conifer", "shrub", "palm", "vine"];
const SIDES: usize = 8;
const BRANCHES_MADE: usize = 1500;
const PATH_MAX: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Plant {
    pub preset: String,
    pub seed: f64,
    pub height: f64,
    pub radius: f64,
    pub levels: f64,
    pub branches: f64,
    pub angle: f64,
    pub droop: f64,
    pub upward: f64,
    pub leaves: f64,
    pub leaf_size: f64,
    pub leaf: String,
    pub bark: String,
    pub path: Option<Vec<V3>>,
}
impl Plant {
    pub fn to_json(&self) -> Value {
        let mut v = json!({"kind":"plant","preset":self.preset,"seed":self.seed,"height":self.height,"radius":self.radius,
            "levels":self.levels,"branches":self.branches,"angle":self.angle,"droop":self.droop,"upward":self.upward,
            "leaves":self.leaves,"leafSize":self.leaf_size,"leaf":self.leaf,"bark":self.bark});
        if let (Some(p), Some(o)) = (&self.path, v.as_object_mut()) {
            o.insert("path".into(), json!(p));
        }
        v
    }
}
/// `DEF[preset]`: height, radius, levels, branches, angle, droop, upward, leaves, leafSize, leaf, bark.
#[allow(clippy::type_complexity)]
fn plant_def(p: &str) -> Option<(f64, f64, f64, f64, f64, f64, f64, f64, f64, &'static str, &'static str)> {
    Some(match p {
        "broadleaf" => (6.0, 0.18, 3.0, 5.0, 50.0, 0.15, 0.35, 22.0, 0.24, "#4f8f3a", "#6b4f36"),
        "conifer" => (7.0, 0.16, 2.0, 8.0, 85.0, 0.3, 0.1, 56.0, 0.32, "#2f5d3a", "#5a4030"),
        "shrub" => (1.2, 0.035, 3.0, 3.0, 45.0, 0.1, 0.4, 14.0, 0.07, "#5c9a45", "#6b5238"),
        "palm" => (5.0, 0.17, 1.0, 8.0, 55.0, 0.6, 0.2, 24.0, 0.6, "#4c8c3c", "#7a654a"),
        "vine" => (3.0, 0.02, 2.0, 6.0, 60.0, 0.35, 0.1, 7.0, 0.09, "#3f7f3f", "#5d5a32"),
        _ => return None,
    })
}
/// `newPlant(preset, seed)`.
pub fn new_plant(preset: &str, seed: f64) -> Plant {
    let name = if plant_def(preset).is_some() { preset } else { "broadleaf" };
    let d = plant_def(name).unwrap_or((6.0, 0.18, 3.0, 5.0, 50.0, 0.15, 0.35, 22.0, 0.24, "#4f8f3a", "#6b4f36"));
    Plant {
        preset: name.into(),
        seed,
        height: d.0,
        radius: d.1,
        levels: d.2,
        branches: d.3,
        angle: d.4,
        droop: d.5,
        upward: d.6,
        leaves: d.7,
        leaf_size: d.8,
        leaf: d.9.into(),
        bark: d.10.into(),
        path: None,
    }
}
/// `cleanPlant(x)`: None when unusable.
pub fn clean_plant(x: &Value) -> Option<Plant> {
    let o = x.as_object()?;
    if o.get("kind").and_then(Value::as_str) != Some("plant") {
        return None;
    }
    let preset = o.get("preset").and_then(Value::as_str)?;
    let d = plant_def(preset)?;
    let mut out = Plant {
        preset: preset.into(),
        seed: js::round(num(o.get("seed"), 0.0, BLADE_SEED_MAX, 1.0)),
        height: num(o.get("height"), 0.05, 100.0, d.0),
        radius: num(o.get("radius"), 0.001, 5.0, d.1),
        levels: js::round(num(o.get("levels"), 1.0, 4.0, d.2)),
        branches: js::round(num(o.get("branches"), 0.0, 8.0, d.3)),
        angle: num(o.get("angle"), 10.0, 110.0, d.4),
        droop: num(o.get("droop"), 0.0, 1.0, d.5),
        upward: num(o.get("upward"), 0.0, 1.0, d.6),
        leaves: js::round(num(o.get("leaves"), 0.0, 60.0, d.7)),
        leaf_size: num(o.get("leafSize"), 0.005, 3.0, d.8),
        leaf: hex_or(o.get("leaf"), d.9),
        bark: hex_or(o.get("bark"), d.10),
        path: None,
    };
    if preset == "vine" {
        if let Some(a) = o.get("path").and_then(Value::as_array) {
            let path: Vec<V3> = a.iter().take(PATH_MAX).filter_map(|q| v3_of(Some(q), 1e6)).collect();
            if path.len() > 1 {
                out.path = Some(path);
            }
        }
    }
    Some(out)
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let l = hyp(a);
    if l > 1e-12 { mul(a, 1.0 / l) } else { [0.0, 0.0, 1.0] }
}
/// A unit vector square to d, near `like` when given.
fn square(d: V3, like: Option<V3>) -> V3 {
    if let Some(like) = like {
        let v = sub(like, mul(d, dot(like, d)));
        if hyp(v) > 1e-9 {
            return norm(v);
        }
    }
    norm(if d[2].abs() < 0.9 { cross(d, [0.0, 0.0, 1.0]) } else { cross(d, [1.0, 0.0, 0.0]) })
}

/// A polyline with lengths (`line(pts)`): `at(s)` gives the point and the direction.
#[derive(Clone, Debug)]
pub struct Line {
    pts: Vec<V3>,
    pub marks: Vec<f64>,
    pub length: f64,
    pub rings: Option<usize>,
}
impl Line {
    pub fn new(pts: Vec<V3>) -> Line {
        let mut s = vec![0.0];
        for i in 1..pts.len() {
            let l = s[i - 1] + hyp(sub(pts[i], pts[i - 1]));
            s.push(l);
        }
        let length = s.last().copied().unwrap_or(0.0);
        Line { pts, marks: s, length, rings: None }
    }
    pub fn at(&self, x: f64) -> (V3, V3) {
        let n = self.pts.len();
        if n < 2 {
            return (self.pts.first().copied().unwrap_or([0.0; 3]), [0.0, 0.0, 1.0]);
        }
        let s = &self.marks;
        let mut i = 1;
        while i < n - 1 && s[i] < x {
            i += 1;
        }
        let seg = s[i] - s[i - 1];
        let f = if seg > 0.0 { 1.0f64.min(0.0f64.max((x - s[i - 1]) / seg)) } else { 0.0 };
        (add(self.pts[i - 1], mul(sub(self.pts[i], self.pts[i - 1]), f)), norm(sub(self.pts[i], self.pts[i - 1])))
    }
}
/// `finer(L)`: the same polyline with enough marks that a tube along it keeps to its bends.
pub fn finer(l: &Line) -> Line {
    let n = 160.0f64.min(12.0f64.max(l.marks.len() as f64 * 4.0)) as usize;
    Line { rings: Some(n), ..l.clone() }
}
/// `course(from, dir, length, S, R, {bend, wander})`: the way a branch goes.
pub fn course(from: V3, dir: V3, length: f64, upward: f64, droop: f64, r: &mut Rng, bend: f64, wander: f64) -> Line {
    let n = 14usize;
    let mut pts = vec![from];
    let (mut d, mut p) = (dir, from);
    for i in 1..=n {
        let t = i as f64 / n as f64;
        let x = (r.next() - 0.5) * wander;
        let y = (r.next() - 0.5) * wander;
        let z = bend * (upward * 0.16 - droop * 0.34 * t) + (r.next() - 0.5) * wander * 0.5;
        d = norm(add(d, [x, y, z]));
        p = add(p, mul(d, length / n as f64));
        pts.push(p);
    }
    Line::new(pts)
}

#[derive(Clone, Debug)]
struct Kid {
    t: f64,
    turn: f64,
    len: f64,
    r: f64,
    level: f64,
    second: bool,
}
struct Hole {
    kid: Kid,
    s: f64,
    h: f64,
}
struct Mark {
    s: f64,
    hole: Option<usize>,
}
struct Base {
    ring: Option<Vec<usize>>,
    u: Option<V3>,
    turn: f64,
}
struct RingRec {
    ring: Vec<usize>,
    p: V3,
    d: V3,
    u: V3,
    r: f64,
    hole: Option<usize>,
}
struct Fork {
    kid: Kid,
    lp: Vec<usize>,
    at: V3,
    radial: V3,
    along: V3,
    rp: f64,
}

/// What `growPlant` returns: the mesh arrays and the counts.
#[derive(Clone, Debug)]
pub struct PlantGrown {
    pub arrays: FaceArrays,
    pub wood_faces: usize,
    pub branches: usize,
    pub leaves: usize,
}

struct Grower<'a> {
    s: &'a Plant,
    r: Rng,
    out: Faces,
    branches: usize,
    leaves: usize,
    wood: usize,
}
const GOLDEN: f64 = 2.399963229728653;
const TAU: f64 = std::f64::consts::PI * 2.0;
/// Shared with `grow_fur`.
pub const TAU_PUB: f64 = TAU;
/// `num(v, [lo, hi], d)`.
pub fn num_pub(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    num(v, lo, hi, d)
}
/// `hex(v, d)`.
pub fn hex_or_pub(v: Option<&Value>, d: &str) -> String {
    hex_or(v, d)
}

impl Grower<'_> {
    fn leaf(&mut self, at: V3, dir: V3, size: f64) {
        let d = norm(dir);
        let side = square(d, Some(cross(d, [0.0, 0.0, 1.0])));
        let up = cross(side, d);
        let tilt = (self.r.next() - 0.5) * 1.6;
        let s = add(mul(side, tilt.jcos()), mul(up, tilt.jsin()));
        let w = size * if self.s.preset == "conifer" { 0.14 } else { 0.3 };
        let mid = add(at, mul(d, size * 0.45));
        let card = vec![
            self.out.point_v(at),
            self.out.point_v(add(mid, mul(s, w))),
            self.out.point_v(add(at, mul(d, size))),
            self.out.point_v(add(mid, mul(s, -w))),
        ];
        self.out.sheet(&[card], 1, norm(cross(s, d)), 0.0015f64.max(size * 0.012));
        self.leaves += 1;
    }
    fn leaves_along(&mut self, l: &Line, from: f64, count: f64, size: f64) {
        let mut i = 0.0;
        while i < count {
            let last = i == count - 1.0;
            let x = l.length * if last { 1.0 } else { from + (1.0 - from) * self.r.next() };
            let (p, d) = l.at(x);
            let az = self.r.next() * TAU;
            let u = square(d, None);
            let v = cross(d, u);
            let r = add(mul(u, az.jcos()), mul(v, az.jsin()));
            let dir = if last { d } else { add(add(mul(d, 0.5), r), [0.0, 0.0, -self.s.droop * 0.5]) };
            let sz = size * (0.7 + self.r.next() * 0.6);
            self.leaf(p, dir, sz);
            i += 1.0;
        }
    }
    fn tube(&mut self, l: &Line, r0: f64, r1: f64, base: &Base, kids: &mut [Kid]) -> Vec<Fork> {
        self.branches += 1;
        let len = l.length;
        let mut holes: Vec<Hole> = vec![];
        kids.sort_by(|a, b| (a.t - b.t).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut edge = len * 0.04;
        for i in 0..kids.len() {
            let k = &kids[i];
            let s = k.t * len;
            let next = if i + 1 < kids.len() { kids[i + 1].t * len } else { len };
            let h = js::min(js::min(js::min(k.r * 0.8, (s - edge) * 0.9), (next - s) * 0.45), (len - s) * 0.9);
            if h <= len * 1e-4 {
                continue;
            }
            holes.push(Hole { kid: k.clone(), s, h });
            edge = s + h;
        }
        let mut marks: Vec<Mark> = vec![];
        let n = l.rings.unwrap_or(7);
        for i in 0..=n {
            let s = (len * i as f64) / n as f64;
            if !holes.iter().any(|o| s > o.s - o.h - len * 0.02 && s < o.s + o.h + len * 0.02) {
                marks.push(Mark { s, hole: None });
            }
        }
        for (hi, o) in holes.iter().enumerate() {
            marks.push(Mark { s: o.s - o.h, hole: None });
            marks.push(Mark { s: o.s, hole: Some(hi) });
            marks.push(Mark { s: o.s + o.h, hole: None });
        }
        marks.sort_by(|a, b| (a.s - b.s).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut rings: Vec<RingRec> = vec![];
        let mut u = match base.u {
            Some(u) => u,
            None => square(l.at(0.0).1, None),
        };
        for m in &marks {
            if base.ring.is_some() && m.s <= 0.0 {
                continue;
            }
            let (p, d) = l.at(m.s);
            let r = r0 + (r1 - r0) * (m.s / len);
            u = square(d, Some(u));
            let v = cross(d, u);
            let a0 = if base.ring.is_some() { base.turn } else { 0.0 };
            let mut ring = vec![];
            for k in 0..SIDES {
                let a = a0 + (k as f64 * TAU) / SIDES as f64;
                ring.push(self.out.point_v(add(p, mul(add(mul(u, a.jcos()), mul(v, a.jsin())), r))));
            }
            rings.push(RingRec { ring, p, d, u, r, hole: m.hole });
        }
        if let Some(br) = &base.ring {
            rings.insert(0, RingRec { ring: br.clone(), p: [0.0; 3], d: [0.0; 3], u: [0.0; 3], r: 0.0, hole: None });
        } else if let Some(f) = rings.first() {
            let mut v = f.ring.clone();
            v.reverse();
            self.out.face(v, 0);
            self.wood += 1;
        }
        let mut open: std::collections::HashSet<usize> = Default::default();
        let mut forks = vec![];
        let nr = rings.len();
        for i in 0..nr {
            let g = &rings[i];
            let Some(hi) = g.hole else { continue };
            if i < 1 || i + 2 > nr {
                continue;
            }
            let kid = &holes[hi].kid;
            let az = kid.turn;
            let v = cross(g.d, g.u);
            let j = ((js::round((az / TAU) * SIDES as f64) as i64 - 1).rem_euclid(SIDES as i64)) as usize;
            for q in 0..2 {
                for row in [i - 1, i] {
                    open.insert(row * SIDES + ((j + q) % SIDES));
                }
            }
            let at = |row: usize, q: usize| rings[row].ring[(j + q) % SIDES];
            let lp = vec![at(i - 1, 0), at(i - 1, 1), at(i - 1, 2), at(i, 2), at(i + 1, 2), at(i + 1, 1), at(i + 1, 0), at(i, 0)];
            let mid = ((j + 1) as f64 * TAU) / SIDES as f64;
            let radial = add(mul(g.u, mid.jcos()), mul(v, mid.jsin()));
            forks.push(Fork { kid: kid.clone(), lp, at: add(g.p, mul(radial, g.r)), radial, along: g.d, rp: g.r });
        }
        for i in 0..nr.saturating_sub(1) {
            let (a, b) = (&rings[i].ring, &rings[i + 1].ring);
            for k in 0..SIDES {
                if open.contains(&(i * SIDES + k)) {
                    continue;
                }
                self.out.face(vec![a[k], a[(k + 1) % SIDES], b[(k + 1) % SIDES], b[k]], 0);
                self.wood += 1;
            }
        }
        if let Some(last) = rings.last() {
            self.out.face(last.ring.clone(), 0);
            self.wood += 1;
        }
        forks
    }
    fn child_base(&mut self, f: &Fork) -> (Base, V3, V3) {
        let a = (110.0f64.min(10.0f64.max(self.s.angle + (self.r.next() - 0.5) * 14.0)) * std::f64::consts::PI) / 180.0;
        let d = norm(add(mul(f.along, a.jcos()), mul(f.radial, a.jsin())));
        let start = add(f.at, mul(d, f.kid.r * 0.9 + f.rp * 0.15));
        let u = square(d, None);
        let v = cross(d, u);
        let i0 = f.lp[0] * 3;
        let pt = [self.out.p[i0], self.out.p[i0 + 1], self.out.p[i0 + 2]];
        let q = sub(pt, f.at);
        (Base { ring: Some(f.lp.clone()), u: Some(u), turn: dot(q, v).jatan2(dot(q, u)) }, start, d)
    }
    fn want_kids(&mut self, len: f64, r: f64, count: f64, level: f64, from: f64, pair: bool) -> Vec<Kid> {
        let mut kids = vec![];
        let mut turn = self.r.next() * TAU;
        let mut i = 0.0;
        while i < count {
            let t = from + (0.93 - from) * ((i + 0.3 + self.r.next() * 0.4) / count);
            let taper = 1.0 - (if pair { 0.82 } else { 0.45 }) * ((t - from) / (1.0 - from));
            let kid = Kid { t, turn, len: len * taper * (0.8 + self.r.next() * 0.4), r: r * (1.0 - 0.7 * t) * 0.75, level, second: false };
            kids.push(kid.clone());
            if pair {
                let l2 = len * taper * (0.8 + self.r.next() * 0.4);
                kids.push(Kid { t: t + 1e-9, turn: turn + std::f64::consts::PI, len: l2, second: true, ..kid });
            }
            turn += if pair { std::f64::consts::PI / 2.0 } else { GOLDEN };
            i += 1.0;
        }
        kids
    }
    fn branch(&mut self, l: &Line, r0: f64, base: &Base, mut kids: Vec<Kid>) {
        let forks = self.tube(l, r0, (r0 * 0.18).max(1e-4), base, &mut kids);
        for f in forks {
            if self.branches >= BRANCHES_MADE {
                self.out.face(f.lp.clone(), 0);
                self.wood += 1;
                continue;
            }
            let (cb, start, d) = self.child_base(&f);
            let last = f.kid.level + 1.0 >= self.s.levels;
            let cl = course(start, d, f.kid.len, self.s.upward, self.s.droop, &mut self.r, 1.0, 0.09);
            let more = if last {
                vec![]
            } else {
                let c = 1.0f64.max(self.s.branches - 1.0 + js::round(self.r.next() * 1.4 - 0.7));
                self.want_kids(f.kid.len * 0.55, f.kid.r, c, f.kid.level + 1.0, 0.25, false)
            };
            self.branch(&cl, f.kid.r, &cb, more);
            if self.s.leaves != 0.0 && f.kid.level >= self.s.levels - 2.0 {
                let c = 1.0f64.max(js::round(self.s.leaves * (0.7 + self.r.next() * 0.6)));
                self.leaves_along(&cl, 0.3, c, self.s.leaf_size);
            }
        }
    }
}

/// `growPlant(plant)`: the recipe vetted by `cleanPlant`, or the default plant when it is unusable.
pub fn grow_plant(plant: &Value) -> PlantGrown {
    let s = clean_plant(plant).unwrap_or_else(|| new_plant("broadleaf", 1.0));
    grow_plant_clean(&s)
}

pub fn grow_plant_clean(s: &Plant) -> PlantGrown {
    let mut g = Grower { s, r: rng(s.seed), out: Faces::new(vec![s.bark.clone(), s.leaf.clone()]), branches: 0, leaves: 0, wood: 0 };
    let (h, r) = (s.height, s.radius);
    let ground = Base { ring: None, u: None, turn: 0.0 };
    if s.preset == "shrub" {
        let stems = 4.0 + (g.r.next() * 3.0).floor();
        let mut i = 0.0;
        while i < stems {
            let a = (i * TAU) / stems + g.r.next() * 0.6;
            let lean = 0.25 + g.r.next() * 0.45;
            let from = [a.jcos() * r * 2.2, a.jsin() * r * 2.2, 0.0];
            let dir = norm([a.jcos() * lean, a.jsin() * lean, 1.0]);
            let hh = h * (0.65 + g.r.next() * 0.35);
            let l = course(from, dir, hh, s.upward, s.droop, &mut g.r, 0.7, 0.09);
            let kids = if s.levels > 1.0 { g.want_kids(l.length * 0.55, r * 0.8, s.branches, 1.0, 0.3, false) } else { vec![] };
            g.branch(&l, r * 0.8, &Base { ring: None, u: None, turn: 0.0 }, kids);
            if s.leaves != 0.0 {
                g.leaves_along(&l, 0.45, s.leaves, s.leaf_size);
            }
            i += 1.0;
        }
    } else if s.preset == "palm" {
        let lean = [(g.r.next() - 0.5) * 0.25, (g.r.next() - 0.5) * 0.25];
        let mut pts = vec![];
        for i in 0..=14 {
            let t = i as f64 / 14.0;
            pts.push([lean[0] * h * t * t, lean[1] * h * t * t, h * t]);
        }
        let l = Line::new(pts.clone());
        g.branch(&l, r, &ground, vec![]);
        let top = pts[pts.len() - 1];
        let fronds = 3.0f64.max(s.branches + js::round(g.r.next() * 3.0 - 1.0));
        let mut i = 0.0;
        while i < fronds {
            let a = i * GOLDEN + g.r.next() * 0.3;
            let lift = std::f64::consts::PI / 2.0 - (s.angle * std::f64::consts::PI) / 180.0 + (g.r.next() - 0.3) * 0.7;
            let mut d = [a.jcos() * lift.jcos(), a.jsin() * lift.jcos(), lift.jsin()];
            let mut p = top;
            let mut rib = vec![p];
            let reach = h * 0.45 * (0.8 + g.r.next() * 0.3);
            for _ in 0..10 {
                d = norm(add(d, [0.0, 0.0, -(0.08 + s.droop * 0.3)]));
                p = add(p, mul(d, reach / 10.0));
                rib.push(p);
            }
            let f = Line::new(rib);
            let pairs = s.leaves;
            let mut k = 0.0;
            while k < pairs {
                let t = (k + 0.5) / pairs;
                let (qp, qd) = f.at(f.length * t);
                let side = square(qd, Some(cross(qd, [0.0, 0.0, 1.0])));
                let size = s.leaf_size * (1.0 - 0.55 * t);
                for sg in [1.0, -1.0] {
                    g.leaf(qp, add(add(mul(side, sg), mul(qd, 0.7)), [0.0, 0.0, -s.droop * 0.4]), size);
                }
                k += 1.0;
            }
            i += 1.0;
        }
    } else if s.preset == "vine" {
        let pts = match &s.path {
            Some(p) => p.clone(),
            None => (0..25)
                .map(|i| {
                    let t = i as f64 / 24.0;
                    [(t * 7.0).jsin() * h * 0.08, t * h * 0.15, t * h]
                })
                .collect(),
        };
        let l = Line::new(pts);
        let count = 2.0f64.max(js::round(120.0f64.min((l.length / 0.05f64.max(s.leaf_size * 3.5)) * (s.branches / 6.0))));
        let mut kids = vec![];
        let mut turn = g.r.next() * TAU;
        let mut i = 0.0;
        while i < count {
            let t = (i + 0.3 + g.r.next() * 0.4) / count;
            let len = s.leaf_size * (2.0 + g.r.next() * 2.5);
            kids.push(Kid { t, turn, len, r: r * 0.7, level: 1.0, second: false });
            turn += GOLDEN;
            i += 1.0;
        }
        let forks = g.tube(&finer(&l), r, r * 0.45, &ground, &mut kids);
        for f in forks {
            let (cb, start, d) = g.child_base(&f);
            let cl = course(start, d, f.kid.len, s.upward, s.droop, &mut g.r, 1.0, 0.25);
            g.tube(&cl, f.kid.r * 0.7, f.kid.r * 0.2, &cb, &mut []);
            if s.leaves != 0.0 {
                let c = 1.0f64.max(js::round(s.leaves * (0.7 + g.r.next() * 0.6)));
                g.leaves_along(&cl, 0.15, c, s.leaf_size);
            }
        }
        if s.leaves != 0.0 {
            g.leaves_along(&l, 0.0, js::round(count * 1.5), s.leaf_size);
        }
    } else {
        let conifer = s.preset == "conifer";
        let (up, dr) = if conifer { (0.2, 0.0) } else { (s.upward, s.droop) };
        let trunk = course(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            h * if conifer { 1.0 } else { 0.72 },
            up,
            dr,
            &mut g.r,
            if conifer { 0.2 } else { 0.25 },
            if conifer { 0.03 } else { 0.1 },
        );
        let kids = if conifer {
            let c = s.branches + js::round(g.r.next() * 2.0 - 1.0);
            let mut k = g.want_kids(h * 0.34, r, c, 1.0, 0.14, true);
            for q in k.iter_mut() {
                if q.second {
                    q.t = 0.96f64.min(q.t + 0.035);
                }
            }
            k
        } else {
            let c = s.branches + 1.0 + js::round(g.r.next() * 1.4 - 0.7);
            g.want_kids(h * 0.5, r, c, 1.0, 0.32, false)
        };
        g.branch(&trunk, r, &ground, if s.levels > 1.0 || conifer { kids } else { vec![] });
        if s.leaves != 0.0 {
            g.leaves_along(&trunk, if conifer { 0.85 } else { 0.75 }, s.leaves, s.leaf_size);
        }
    }
    PlantGrown { arrays: g.out.arrays(), wood_faces: g.wood, branches: g.branches, leaves: g.leaves }
}

// ------------------------------------------------------------------------------------------------ grow-mesh.js

/// A cleaned grow recipe.
#[derive(Clone, Debug, PartialEq)]
pub enum Grow {
    Plant(Plant),
    Blades(Blades),
}
/// `cleanGrow(x)`: `cleanPlant(x) || cleanBlades(x)`.
pub fn clean_grow(x: &Value) -> Option<Grow> {
    clean_plant(x).map(Grow::Plant).or_else(|| clean_blades(x).map(Grow::Blades))
}
/// What `growMesh` returns.
#[derive(Debug)]
pub struct GrowMesh {
    pub mesh: Mesh,
    pub triangles: usize,
    pub blades: Option<usize>,
    pub wanted: Option<f64>,
    pub area: Option<f64>,
    pub branches: Option<usize>,
    pub leaves: Option<usize>,
}
/// `growMesh(grow)`: blades when `kind` is "blades", else a plant.
pub fn grow_mesh(grow: &Value) -> GrowMesh {
    if grow.get("kind").and_then(Value::as_str) == Some("blades") {
        let r = grow_blades(grow);
        GrowMesh {
            mesh: r.arrays.to_mesh(),
            triangles: r.arrays.triangles,
            blades: Some(r.blades),
            wanted: Some(r.wanted),
            area: Some(r.area),
            branches: None,
            leaves: None,
        }
    } else {
        let r = grow_plant(grow);
        GrowMesh {
            mesh: r.arrays.to_mesh(),
            triangles: r.arrays.triangles,
            blades: None,
            wanted: None,
            area: None,
            branches: Some(r.branches),
            leaves: Some(r.leaves),
        }
    }
}
