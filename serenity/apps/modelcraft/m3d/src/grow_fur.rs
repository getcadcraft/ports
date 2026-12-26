//! `grow/fur.js` and `grow/fur-grown.js` (0.16.0) — fur and hair on a mesh. Roots are picked on the triangles of the mesh
//! at rest, put on the same triangle of the mesh as shown, and combed by guides. Strand points are single-precision
//! (the JavaScript keeps them in `Float32Array`s), so they are `f32` here too.
//!
//! Not ported: the per-definition cache of `furOf` (a WeakMap keyed on definition revisions; `fur_of` grows afresh).

use crate::grow::{FaceArrays, Faces, TAU_PUB, hex_or_pub, num_pub, rng};
use crate::js;
use crate::jsmath::JsMath;
use crate::mesh_ws::{Mesh, Triangulated};
use serde_json::{Value, json};
use std::collections::HashMap;

type V3 = [f64; 3];

pub const SEED_MAX: f64 = 2_147_483_647.0;
pub const STRANDS_MAX: usize = 100_000;
pub const GUIDES_MAX: usize = 600;
pub const LAYER_LENGTH: &str = "fur.length";
pub const LAYER_DENSITY: &str = "fur.density";
pub const DEFAULT_STRANDS: f64 = 6000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub p: V3,
    pub d: V3,
    pub r: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Fur {
    pub seed: f64,
    pub density: f64,
    pub length: f64,
    pub radius: f64,
    pub segments: f64,
    pub curl: f64,
    pub turns: f64,
    pub clump: f64,
    pub frizz: f64,
    pub colour: String,
    pub tip: String,
    pub guides: Vec<Guide>,
}
impl Fur {
    pub fn to_json(&self) -> Value {
        let g: Vec<Value> = self.guides.iter().map(|g| json!({"p": g.p, "d": g.d, "r": g.r})).collect();
        json!({"kind":"fur","seed":self.seed,"density":self.density,"length":self.length,"radius":self.radius,"segments":self.segments,
            "curl":self.curl,"turns":self.turns,"clump":self.clump,"frizz":self.frizz,"colour":self.colour,"tip":self.tip,"guides":g})
    }
}

fn vec3(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut o = [0.0; 3];
    for (k, x) in a.iter().enumerate() {
        let f = x.as_f64()?;
        if !f.is_finite() || f.abs() > 1e7 {
            return None;
        }
        o[k] = f;
    }
    Some(o)
}

/// `newFur(area, seed)`: a new coat for a surface of `area` square metres.
pub fn new_fur(area: f64, seed: f64) -> Fur {
    let a = if area > 0.0 { area } else { 1.0 };
    let size = a.sqrt();
    let fixed = |x: f64, n: usize| js::str_num(&js::to_fixed(x, n));
    Fur {
        seed,
        density: 4_000_000.0f64.min(1.0f64.max(js::round(DEFAULT_STRANDS / a))),
        length: {
            let v = fixed(size * 0.09, 4);
            if v.is_finite() { 3.0f64.min(0.001f64.max(v)) } else { 0.05 }
        },
        radius: {
            let v = fixed(size * 0.0012, 5);
            if v.is_finite() { 0.02f64.min(0.00002f64.max(v)) } else { 0.001 }
        },
        segments: 6.0,
        curl: 0.0,
        turns: 3.0,
        clump: 0.0,
        frizz: 0.1,
        colour: "#8a5a34".into(),
        tip: "#c9955f".into(),
        guides: vec![],
    }
}

/// `cleanFur(x)`: None when unusable.
pub fn clean_fur(x: &Value) -> Option<Fur> {
    let o = x.as_object()?;
    if o.get("kind").and_then(Value::as_str) != Some("fur") {
        return None;
    }
    let mut guides = vec![];
    if let Some(a) = o.get("guides").and_then(Value::as_array) {
        for g in a.iter().take(GUIDES_MAX) {
            let (Some(p), Some(d)) = (vec3(g.get("p")), vec3(g.get("d"))) else { continue };
            match g.get("r").and_then(Value::as_f64) {
                Some(r) if r > 0.0 && r <= 1e6 => guides.push(Guide { p, d, r }),
                _ => {}
            }
        }
    }
    let colour = hex_or_pub(o.get("colour"), "#8a5a34");
    Some(Fur {
        seed: js::round(num_pub(o.get("seed"), 0.0, SEED_MAX, 1.0)),
        density: num_pub(o.get("density"), 1.0, 4_000_000.0, 2000.0),
        length: num_pub(o.get("length"), 0.001, 3.0, 0.05),
        radius: num_pub(o.get("radius"), 0.00002, 0.02, 0.001),
        segments: js::round(num_pub(o.get("segments"), 2.0, 12.0, 6.0)),
        curl: num_pub(o.get("curl"), 0.0, 1.0, 0.0),
        turns: num_pub(o.get("turns"), 0.0, 12.0, 3.0),
        clump: num_pub(o.get("clump"), 0.0, 1.0, 0.0),
        frizz: num_pub(o.get("frizz"), 0.0, 1.0, 0.1),
        tip: hex_or_pub(o.get("tip"), &colour),
        colour,
        guides,
    })
}

/// `addGuide(guides, p, d, r)`: the guides with one more stroke.
pub fn add_guide(guides: &[Guide], p: V3, d: V3, r: f64) -> Vec<Guide> {
    let l = js::hypot3(d[0], d[1], d[2]);
    if !(l > 0.0) || !(r > 0.0) {
        return guides.to_vec();
    }
    let u = [d[0] / l, d[1] / l, d[2] / l];
    let mut out: Vec<Guide> = guides.to_vec();
    let mut merged = false;
    for g in out.iter_mut() {
        if js::hypot3(g.p[0] - p[0], g.p[1] - p[1], g.p[2] - p[2]) > r / 3.0 {
            continue;
        }
        let m = [g.d[0] * 0.35 + u[0] * 0.65, g.d[1] * 0.35 + u[1] * 0.65, g.d[2] * 0.35 + u[2] * 0.65];
        let ml = js::hypot3(m[0], m[1], m[2]);
        g.d = if ml > 1e-9 { [m[0] / ml, m[1] / ml, m[2] / ml] } else { u };
        g.r = r;
        merged = true;
    }
    if !merged {
        out.push(Guide { p, d: u, r });
    }
    let n = out.len();
    if n > GUIDES_MAX { out.split_off(n - GUIDES_MAX) } else { out }
}

/// What `hitMesh` returns: the triangle, its three weights, the distance and the point.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub tri: usize,
    pub w: [f64; 3],
    pub t: f64,
    pub p: V3,
}

fn tri_pos(mesh: &Mesh, t: &Triangulated, i: usize) -> [V3; 3] {
    let at = |k: usize| mesh.pos(mesh.half_edge_vertex(t.tri[i * 3 + k]));
    [at(0), at(1), at(2)]
}

/// `hitMesh(mesh, T, o, d)`: the ray's first triangle; `t` = `mesh.triangulate()`.
pub fn hit_mesh(mesh: &Mesh, t: &Triangulated, o: V3, d: V3) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for i in 0..t.n {
        let [pa, pb, pc] = tri_pos(mesh, t, i);
        let (ax, ay, az) = (pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]);
        let (bx, by, bz) = (pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]);
        let (px, py, pz) = (d[1] * bz - d[2] * by, d[2] * bx - d[0] * bz, d[0] * by - d[1] * bx);
        let det = ax * px + ay * py + az * pz;
        if det > -1e-14 && det < 1e-14 {
            continue;
        }
        let (sx, sy, sz) = (o[0] - pa[0], o[1] - pa[1], o[2] - pa[2]);
        let u = (sx * px + sy * py + sz * pz) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let (qx, qy, qz) = (sy * az - sz * ay, sz * ax - sx * az, sx * ay - sy * ax);
        let v = (d[0] * qx + d[1] * qy + d[2] * qz) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let tt = (bx * qx + by * qy + bz * qz) / det;
        if tt > 0.0 && best.as_ref().is_none_or(|b| tt < b.t) {
            best = Some(Hit { tri: i, w: [1.0 - u - v, u, v], t: tt, p: [o[0] + d[0] * tt, o[1] + d[1] * tt, o[2] + d[2] * tt] });
        }
    }
    best
}

/// A triangle's frame: t along its first side, n its normal, b = n × t.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub t: V3,
    pub b: V3,
    pub n: V3,
    pub area: f64,
}
/// `frame(P, a, b, c)`: None when the triangle has no area.
pub fn frame(pa: V3, pb: V3, pc: V3) -> Option<Frame> {
    let (mut tx, mut ty, mut tz) = (pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]);
    let (ux, uy, uz) = (pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]);
    let (mut nx, mut ny, mut nz) = (ty * uz - tz * uy, tz * ux - tx * uz, tx * uy - ty * ux);
    let nl = js::hypot3(nx, ny, nz);
    let tl = js::hypot3(tx, ty, tz);
    if !(nl > 0.0) || !(tl > 0.0) {
        return None;
    }
    nx /= nl;
    ny /= nl;
    nz /= nl;
    tx /= tl;
    ty /= tl;
    tz /= tl;
    Some(Frame { t: [tx, ty, tz], b: [ny * tz - nz * ty, nz * tx - nx * tz, nx * ty - ny * tx], n: [nx, ny, nz], area: nl / 2.0 })
}

/// `toRest(rest, shown, T, tri, d)`: a way on the mesh as shown → the same way at rest, through the frames of the same
/// triangle in both.
pub fn to_rest(rest: &Mesh, shown: &Mesh, t: &Triangulated, tri: usize, d: V3) -> V3 {
    let f = |m: &Mesh| {
        let [a, b, c] = tri_pos(m, t, tri);
        frame(a, b, c)
    };
    let (Some(a), Some(b)) = (f(rest), f(shown)) else { return d };
    let dt = |u: V3, v: V3| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let (x, y, z) = (dt(d, b.t), dt(d, b.b), dt(d, b.n));
    [0usize, 1, 2].map(|k| a.t[k] * x + a.b[k] * y + a.n[k] * z)
}

/// `vertexNormals(mesh, T)` of fur.js: smooth area-weighted vertex normals (three numbers a vertex).
fn vertex_normals_fur(mesh: &Mesh, t: &Triangulated) -> Vec<f64> {
    let mut n = vec![0.0; mesh.nv * 3];
    for i in 0..t.n {
        let ids = [0usize, 1, 2].map(|k| mesh.half_edge_vertex(t.tri[i * 3 + k]));
        let [a, b, c] = tri_pos(mesh, t, i);
        let (ux, uy, uz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let (vx, vy, vz) = (c[0] - a[0], c[1] - a[1], c[2] - a[2]);
        let nn = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
        for v in ids {
            for k in 0..3 {
                if let Some(x) = n.get_mut(v as usize * 3 + k) {
                    *x += nn[k];
                }
            }
        }
    }
    n
}

/// What `growFur` returns.
#[derive(Clone, Debug, Default)]
pub struct FurGrown {
    pub n: usize,
    pub segs: usize,
    pub pts: Vec<f32>,
    pub radius: Vec<f32>,
    pub wanted: f64,
    pub bases: Vec<f32>,
    pub clumps: Option<Vec<i32>>,
}

struct Root {
    rest: V3,
    at: V3,
    n: V3,
    tri: usize,
    v: [i32; 3],
    q: [i32; 3],
    len: f64,
    phase: f64,
    j1: f64,
    j2: f64,
}

fn imul(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b)
}

/// `growFur(recipe, rest, shown)`: `shown` is used alone when its faces differ from `rest`'s (modifiers). Pass the same mesh
/// for both when there is no difference (the JavaScript's `shown = rest`).
pub fn grow_fur(recipe: &Value, rest: Option<&Mesh>, shown: &Mesh) -> FurGrown {
    match clean_fur(recipe) {
        Some(s) if shown.nf != 0 => grow_fur_clean(&s, rest, shown),
        _ => FurGrown::default(),
    }
}

pub fn grow_fur_clean(s: &Fur, rest: Option<&Mesh>, shown: &Mesh) -> FurGrown {
    let r: &Mesh = match rest {
        Some(m) if m.nv == shown.nv && m.nf == shown.nf => m,
        _ => shown,
    };
    let t = r.triangulate(false);
    let shown_is_r = std::ptr::eq(shown, r);
    let ts_own;
    let ts: &Triangulated = if shown_is_r {
        &t
    } else {
        ts_own = shown.triangulate(false);
        &ts_own
    };
    let same = ts.n == t.n;
    let tr: &Triangulated = if same { &t } else { ts };
    let base: &Mesh = if same { r } else { shown };
    let tq: &Triangulated = if same { ts } else { tr };
    let len_map = r.attr_array(LAYER_LENGTH);
    let den_map = r.attr_array(LAYER_DENSITY);
    let nq = vertex_normals_fur(shown, tq);
    let hv = |m: &Mesh, tt: &Triangulated, i: usize| [0usize, 1, 2].map(|k| m.half_edge_vertex(tt.tri[i * 3 + k]));
    let mut area = 0.0;
    let mut areas = vec![0.0; tr.n];
    for i in 0..tr.n {
        let [a, b, c] = tri_pos(base, tr, i);
        areas[i] = frame(a, b, c).map_or(0.0, |f| f.area);
        area += areas[i];
    }
    let wanted = js::round(area * s.density);
    let density = if wanted > STRANDS_MAX as f64 { STRANDS_MAX as f64 / area } else { s.density };
    let mut roots: Vec<Root> = vec![];
    let mut i = 0;
    while i < tr.n && roots.len() < STRANDS_MAX {
        if areas[i] == 0.0 {
            i += 1;
            continue;
        }
        let mut rnd = rng(f64::from((s.seed as i32 ^ imul(i as i32 + 1, 0x9e37_79b1u32 as i32)) as u32));
        let e = areas[i] * density;
        let count = e.floor() + if rnd.next() < e - e.floor() { 1.0 } else { 0.0 };
        let v = hv(base, tr, i);
        let q = hv(shown, tq, i);
        let mut k = 0.0;
        while k < count && roots.len() < STRANDS_MAX {
            let sq = rnd.next().sqrt();
            let u = rnd.next();
            let w = [1.0 - sq, sq * (1.0 - u), sq * u];
            let keep = rnd.next();
            let vary = 0.85 + rnd.next() * 0.3;
            let phase = rnd.next() * TAU_PUB;
            let j1 = rnd.next() - 0.5;
            let j2 = rnd.next() - 0.5;
            k += 1.0;
            let at = |a: Option<&[f64]>| match a {
                Some(a) => w[0] * a[v[0] as usize] + w[1] * a[v[1] as usize] + w[2] * a[v[2] as usize],
                None => 1.0,
            };
            if keep >= at(den_map) {
                continue;
            }
            let len = s.length * at(len_map) * vary;
            if !(len > s.length * 0.02) {
                continue;
            }
            let mix = |f: &dyn Fn(i32) -> V3, ids: [i32; 3]| -> V3 {
                let (a, b, c) = (f(ids[0]), f(ids[1]), f(ids[2]));
                [0usize, 1, 2].map(|k| w[0] * a[k] + w[1] * b[k] + w[2] * c[k])
            };
            let rest_at = mix(&|x| base.pos(x), v);
            let at_v = mix(&|x| shown.pos(x), q);
            let nv = mix(&|x| [nq[x as usize * 3], nq[x as usize * 3 + 1], nq[x as usize * 3 + 2]], q);
            roots.push(Root { rest: rest_at, at: at_v, n: nv, tri: i, v, q, len, phase, j1, j2 });
        }
        i += 1;
    }
    let n = roots.len();
    let segs = s.segments as usize;
    let k1 = segs + 1;
    let mut pts = vec![0.0f32; n * k1 * 3];
    let mut bases = vec![0.0f32; n * 3];
    let mut radius = vec![0.0f32; k1];
    for (k, rr) in radius.iter_mut().enumerate() {
        *rr = (s.radius * (1.0 - 0.8 * (k as f64 / segs as f64))) as f32;
    }
    let mut frames: Option<(Option<Frame>, Option<Frame>)> = None;
    let mut fr_tri = usize::MAX;
    for (i, r) in roots.iter().enumerate() {
        if r.tri != fr_tri {
            fr_tri = r.tri;
            let f = frame(base.pos(r.v[0]), base.pos(r.v[1]), base.pos(r.v[2]));
            let g = frame(shown.pos(r.q[0]), shown.pos(r.q[1]), shown.pos(r.q[2])).or(f);
            frames = Some((f, g));
        }
        let (Some((Some(fr), Some(fs))), true) = (frames, true) else { continue };
        let mut l = js::hypot3(r.n[0], r.n[1], r.n[2]);
        let nn = if l > 0.0 { [r.n[0] / l, r.n[1] / l, r.n[2] / l] } else { fs.n };
        let (mut wsum, mut dx, mut dy, mut dz) = (0.0, 0.0, 0.0, 0.0);
        for g in &s.guides {
            let (x, y, z) = (g.p[0] - r.rest[0], g.p[1] - r.rest[1], g.p[2] - r.rest[2]);
            let d2 = x * x + y * y + z * z;
            let r2 = g.r * g.r;
            if d2 >= r2 {
                continue;
            }
            let f = (1.0 - d2 / r2).powi(2);
            wsum += f;
            dx += g.d[0] * f;
            dy += g.d[1] * f;
            dz += g.d[2] * f;
        }
        let mut lay: Option<V3> = None;
        let mut much = 0.0;
        if wsum > 0.0 {
            let d = [dx / wsum, dy / wsum, dz / wsum];
            let a = d[0] * fr.t[0] + d[1] * fr.t[1] + d[2] * fr.t[2];
            let b = d[0] * fr.b[0] + d[1] * fr.b[1] + d[2] * fr.b[2];
            let c = d[0] * fr.n[0] + d[1] * fr.n[1] + d[2] * fr.n[2];
            let w = [0usize, 1, 2].map(|k| fs.t[k] * a + fs.b[k] * b + fs.n[k] * c);
            let o = w[0] * nn[0] + w[1] * nn[1] + w[2] * nn[2];
            let f = [w[0] - nn[0] * o, w[1] - nn[1] * o, w[2] - nn[2] * o];
            let fl = js::hypot3(f[0], f[1], f[2]);
            if fl > 1e-6 {
                lay = Some([f[0] / fl, f[1] / fl, f[2] / fl]);
                much = 1.0f64.min(wsum * 2.0);
            }
        }
        let side = [0usize, 1, 2].map(|k| fs.t[k] * r.j1 + fs.b[k] * r.j2);
        let e = [0usize, 1, 2].map(|k| nn[(k + 1) % 3] * fs.t[(k + 2) % 3] - nn[(k + 2) % 3] * fs.t[(k + 1) % 3]);
        l = js::hypot3(e[0], e[1], e[2]);
        if l == 0.0 {
            l = 1.0;
        }
        let e1 = [e[0] / l, e[1] / l, e[2] / l];
        let e2 = [0usize, 1, 2].map(|k| nn[(k + 1) % 3] * e1[(k + 2) % 3] - nn[(k + 2) % 3] * e1[(k + 1) % 3]);
        let step = r.len / segs as f64;
        let (mut x, mut y, mut z) = (r.at[0], r.at[1], r.at[2]);
        for k in 0..3 {
            bases[i * 3 + k] = r.at[k] as f32;
        }
        for k in 0..k1 {
            let sd = k as f64 / segs as f64;
            let rad = s.curl * r.len * 0.12 * 1.0f64.min(sd * 3.0);
            let an = r.phase + sd * s.turns * std::f64::consts::PI * 2.0;
            let cx = (an.jcos() - r.phase.jcos()) * rad;
            let cy = (an.jsin() - r.phase.jsin()) * rad;
            let o = (i * k1 + k) * 3;
            pts[o] = (x + e1[0] * cx + e2[0] * cy) as f32;
            pts[o + 1] = (y + e1[1] * cx + e2[1] * cy) as f32;
            pts[o + 2] = (z + e1[2] * cx + e2[2] * cy) as f32;
            let th = if lay.is_some() { much * (std::f64::consts::PI / 2.0) * 0.94 * (0.65 + 0.35 * sd) } else { 0.0 };
            let (co, si) = (th.jcos(), th.jsin());
            let ly = lay.unwrap_or([0.0; 3]);
            let has = lay.is_some();
            let ux = nn[0] * co + if has { ly[0] * si } else { 0.0 } + side[0] * s.frizz * 2.0 * (0.3 + sd);
            let uy = nn[1] * co + if has { ly[1] * si } else { 0.0 } + side[1] * s.frizz * 2.0 * (0.3 + sd);
            let uz = nn[2] * co + if has { ly[2] * si } else { 0.0 } + side[2] * s.frizz * 2.0 * (0.3 + sd);
            let ul = js::hypot3(ux, uy, uz);
            let ul = if ul == 0.0 { 1.0 } else { ul };
            x += (ux / ul) * step;
            y += (uy / ul) * step;
            z += (uz / ul) * step;
        }
    }
    let mut g = FurGrown { n, segs, pts, radius, wanted, bases, clumps: None };
    if s.clump > 0.0 && n > 1 {
        clump_strands(&mut g, &roots, s, area);
    }
    g
}

/// Each strand is drawn toward the strand in the middle of its clump, most at the tip.
fn clump_strands(g: &mut FurGrown, roots: &[Root], s: &Fur, area: f64) {
    let k1 = g.segs + 1;
    let every = 14.0;
    let size0 = ((area / g.n as f64) * every).sqrt();
    let size = if js::truthy(size0) { size0 } else { 1.0 };
    let cell = |v: f64| (v / size).floor() as i64;
    let mut cells: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut pick = rng(f64::from(s.seed as i32 ^ 0x5bd1_e995));
    for (i, r) in roots.iter().enumerate().take(g.n) {
        if pick.next() < 1.0 / every {
            let p = r.rest;
            cells.entry((cell(p[0]), cell(p[1]), cell(p[2]))).or_default().push(i);
        }
    }
    let mut clumps = vec![-1i32; g.n];
    let from = g.pts.clone();
    for i in 0..g.n {
        let p = roots[i].rest;
        let (x, y, z) = (cell(p[0]), cell(p[1]), cell(p[2]));
        let mut best: i64 = -1;
        let mut bd = f64::INFINITY;
        for a in -1..=1 {
            for b in -1..=1 {
                for c in -1..=1 {
                    if let Some(l) = cells.get(&(x + a, y + b, z + c)) {
                        for &j in l {
                            let q = roots[j].rest;
                            let d = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2);
                            if d < bd {
                                bd = d;
                                best = j as i64;
                            }
                        }
                    }
                }
            }
        }
        clumps[i] = best as i32;
        if best < 0 || best as usize == i {
            continue;
        }
        for k in 1..k1 {
            let t = s.clump * (k as f64 / g.segs as f64).powf(1.3) * 0.95;
            let o = (i * k1 + k) * 3;
            let c = (best as usize * k1 + k) * 3;
            for q in 0..3 {
                g.pts[o + q] = (f64::from(from[o + q]) + (f64::from(from[c + q]) - f64::from(from[o + q])) * t) as f32;
            }
        }
    }
    g.clumps = Some(clumps);
}

fn hex3(c: &str) -> [f64; 3] {
    [1usize, 3, 5].map(|i| {
        let p = c.get(i..i + 2).unwrap_or("");
        i64::from_str_radix(p, 16).map(|v| v as f64 / 255.0).unwrap_or(f64::NAN)
    })
}
fn linear(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// `bandColours(root, tip, segs)`: the colour of each segment of a strand, root to tip (hex).
pub fn band_colours(root: &str, tip: &str, segs: usize) -> Vec<String> {
    let (a, b) = (hex3(root), hex3(tip));
    (0..segs)
        .map(|k| {
            let mut s = String::from("#");
            for q in 0..3 {
                let v = js::round((a[q] + (b[q] - a[q]) * ((k as f64 + 0.5) / segs as f64)) * 255.0);
                if v.is_nan() { s.push_str("NaN") } else { s.push_str(&format!("{:02x}", v as i64)) }
            }
            s
        })
        .collect()
}

/// `strandSegments(grown)`: x0 y0 z0 r0 x1 y1 z1 r1 per segment, what the path tracer traces.
pub fn strand_segments(g: &FurGrown) -> Vec<f32> {
    let k1 = g.segs + 1;
    let mut out = Vec::with_capacity(g.n * g.segs * 8);
    for i in 0..g.n {
        for k in 0..g.segs {
            let a = (i * k1 + k) * 3;
            out.extend_from_slice(&[
                g.pts[a],
                g.pts[a + 1],
                g.pts[a + 2],
                g.radius[k],
                g.pts[a + 3],
                g.pts[a + 4],
                g.pts[a + 5],
                g.radius[k + 1],
            ]);
        }
    }
    out
}

/// What `strandLines` and `strandRibbons` return: flat arrays of three numbers a point.
#[derive(Clone, Debug, Default)]
pub struct Lines {
    pub position: Vec<f32>,
    pub color: Vec<f32>,
}
/// `strandLines(grown, colour, tip)`: pairs of points with a strand highlight, colours linear.
pub fn strand_lines(g: &FurGrown, colour: &str, tip: &str) -> Lines {
    let k1 = g.segs + 1;
    let from = hex3(colour).map(linear);
    let to = hex3(tip).map(linear);
    let (lv, hv) = ([0.35, -0.55, 0.76], [0.19, -0.79, 0.58]);
    let mut position = Vec::with_capacity(g.n * g.segs * 6);
    let mut color = Vec::with_capacity(g.n * g.segs * 6);
    let shade = |tx: f64, ty: f64, tz: f64, s: f64| -> [f64; 3] {
        let l = js::hypot3(tx, ty, tz);
        let l = if l == 0.0 { 1.0 } else { l };
        let tl = (tx * lv[0] + ty * lv[1] + tz * lv[2]) / l;
        let th = (tx * hv[0] + ty * hv[1] + tz * hv[2]) / l;
        let diff = 0.35 + 0.75 * 0.0f64.max(1.0 - tl * tl).sqrt();
        let spec = 0.35 * 0.0f64.max(1.0 - th * th).sqrt().powf(24.0) * s;
        let root = 0.45 + 0.55 * s;
        [0usize, 1, 2].map(|q| (from[q] + (to[q] - from[q]) * s) * diff * root + spec)
    };
    for i in 0..g.n {
        for k in 0..g.segs {
            let a = (i * k1 + k) * 3;
            let p = &g.pts;
            let (tx, ty, tz) = (f64::from(p[a + 3] - p[a]), f64::from(p[a + 4] - p[a + 1]), f64::from(p[a + 5] - p[a + 2]));
            for e in 0..2usize {
                position.extend_from_slice(&[p[a + e * 3], p[a + 1 + e * 3], p[a + 2 + e * 3]]);
                let c = shade(tx, ty, tz, (k + e) as f64 / g.segs as f64);
                color.extend_from_slice(&[c[0] as f32, c[1] as f32, c[2] as f32]);
            }
        }
    }
    Lines { position, color }
}

/// `sideOf(t, i)`: the strip's side, across the strand, chosen by the strand's own place.
pub fn side_of(t: V3, i: usize) -> V3 {
    let a = i as f64 * 2.399963;
    let rf = [a.jcos(), a.jsin(), 0.31];
    let s = [t[1] * rf[2] - t[2] * rf[1], t[2] * rf[0] - t[0] * rf[2], t[0] * rf[1] - t[1] * rf[0]];
    let l = js::hypot3(s[0], s[1], s[2]);
    if l > 1e-12 { [s[0] / l, s[1] / l, s[2] / l] } else { [1.0, 0.0, 0.0] }
}

/// What `strandRibbons` returns.
#[derive(Clone, Debug, Default)]
pub struct Ribbons {
    pub position: Vec<f32>,
    pub normal: Vec<f32>,
}
/// `strandRibbons(grown)`: flat strips of triangles.
pub fn strand_ribbons(g: &FurGrown) -> Ribbons {
    let k1 = g.segs + 1;
    let mut position = Vec::with_capacity(g.n * g.segs * 18);
    let mut normal = Vec::with_capacity(g.n * g.segs * 18);
    let p = &g.pts;
    for i in 0..g.n {
        let tip = (i * k1 + g.segs) * 3;
        let root = i * k1 * 3;
        let s = side_of([f64::from(p[tip] - p[root]), f64::from(p[tip + 1] - p[root + 1]), f64::from(p[tip + 2] - p[root + 2])], i);
        for k in 0..g.segs {
            let a = (i * k1 + k) * 3;
            let (r0, r1) = (f64::from(g.radius[k]), f64::from(g.radius[k + 1]));
            let q = |e: usize, side: f64| -> V3 {
                [0usize, 1, 2].map(|c| f64::from(p[a + e * 3 + c]) + s[c] * side * if e == 1 { r1 } else { r0 })
            };
            let t = [f64::from(p[a + 3] - p[a]), f64::from(p[a + 4] - p[a + 1]), f64::from(p[a + 5] - p[a + 2])];
            let nv = [s[1] * t[2] - s[2] * t[1], s[2] * t[0] - s[0] * t[2], s[0] * t[1] - s[1] * t[0]];
            let nl = js::hypot3(nv[0], nv[1], nv[2]);
            let nl = if nl == 0.0 { 1.0 } else { nl };
            for v in [q(0, -1.0), q(0, 1.0), q(1, 1.0), q(0, -1.0), q(1, 1.0), q(1, -1.0)] {
                position.extend_from_slice(&[v[0] as f32, v[1] as f32, v[2] as f32]);
                normal.extend_from_slice(&[(nv[0] / nl) as f32, (nv[1] / nl) as f32, (nv[2] / nl) as f32]);
            }
        }
    }
    Ribbons { position, normal }
}

/// What `furCards` returns: the face arrays and the count of strips.
#[derive(Clone, Debug)]
pub struct Cards {
    pub arrays: FaceArrays,
    pub cards: usize,
}
/// `furCards(grown, recipe)`: one narrowing strip per clump (or per dozen strands when not clumped).
pub fn fur_cards(g: &FurGrown, recipe: &Value) -> Option<Cards> {
    let s = clean_fur(recipe)?;
    let mut out = Faces::new(vec![s.colour.clone()]);
    let k1 = g.segs + 1;
    let p = &g.pts;
    let mut picked: Vec<usize> = vec![];
    let mut pick = rng(f64::from(s.seed as i32 ^ 0x2545_f491));
    for i in 0..g.n {
        if pick.next() < 1.0 / 12.0 {
            picked.push(i);
        }
    }
    if picked.is_empty() && g.n != 0 {
        picked.push(0);
    }
    let spread = picked.len().saturating_sub(1);
    let mut area = 0.0;
    let m = picked.len().min(200);
    for &pi in picked.iter().take(m) {
        let a = pi * 3;
        let mut best = f64::INFINITY;
        for &j in &picked {
            if j == pi {
                continue;
            }
            let b = j * 3;
            let d = js::hypot3(
                f64::from(g.bases[a] - g.bases[b]),
                f64::from(g.bases[a + 1] - g.bases[b + 1]),
                f64::from(g.bases[a + 2] - g.bases[b + 2]),
            );
            if d < best {
                best = d;
            }
        }
        if best < f64::INFINITY {
            area += best;
        }
    }
    let gap = if spread != 0 { area / m as f64 } else { s.length * 0.3 };
    for &i in &picked {
        let tip = (i * k1 + g.segs) * 3;
        let root = i * k1 * 3;
        let sd = side_of([f64::from(p[tip] - p[root]), f64::from(p[tip + 1] - p[root + 1]), f64::from(p[tip + 2] - p[root + 2])], i);
        let mut prev: Option<[usize; 2]> = None;
        for k in 0..k1 {
            let a = (i * k1 + k) * 3;
            let half = gap * 0.8 * (1.0 - 0.85 * (k as f64 / g.segs as f64));
            let q = |c: usize| f64::from(p[a + c]);
            let row = [
                out.point(q(0) - sd[0] * half, q(1) - sd[1] * half, q(2) - sd[2] * half),
                out.point(q(0) + sd[0] * half, q(1) + sd[1] * half, q(2) + sd[2] * half),
            ];
            if let Some(pv) = prev {
                out.face(vec![pv[0], pv[1], row[1], row[0]], 0);
            }
            prev = Some(row);
        }
    }
    Some(Cards { arrays: out.arrays(), cards: picked.len() })
}

/// `furOf(def)`: a mesh definition's coat as it is now (`None` without a recipe or a mesh). The JavaScript keeps the
/// result in a cache keyed on the definition's revisions; here it is grown afresh each call.
pub fn fur_of(fur: Option<&Value>, rest: Option<&Mesh>, shown: Option<&Mesh>) -> Option<FurGrown> {
    let fur = fur.filter(|f| !f.is_null())?;
    let rest = rest?;
    let shown = shown.unwrap_or(rest);
    Some(grow_fur(fur, Some(rest), shown))
}
