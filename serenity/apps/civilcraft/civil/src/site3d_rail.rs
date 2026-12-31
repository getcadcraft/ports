//! site3d-rail.js (0.17.0, 0.7.1 71.26): what the 3D site view adds for a railway track. [`rail_input`] picks the corridors built as tracks,
//! [`rail_mesh`] sweeps each rail along its track as the rail section's outline, [`ballast_mesh`] draws the ballast bed's top between
//! sections, [`sleeper_instances`] gives one box per sleeper every `spacing` along each track, turned with the track and tilted with the
//! cant. Rails and sleepers keep their true size (the ground's vertical exaggeration is for the terrain, as the plants).
//!
//! Tracks and sections are the JS objects (the section's `track` holds `p`, `r`, `z0` and the `shape` of its tracks), read from JSON.

use crate::js::JsHypot;
use std::sync::Arc;

use serde_json::Value;

use crate::js::{JsMath, arr, truthy};
use crate::site3d_clip::Sink;
use crate::site3d_landscape::{Owner, Palette, PlantSet, Proto, rgb_of};

/// `RAIL_COLORS`.
pub const RAIL_COLORS: [(&str, &str); 6] = [
    ("rail", "#6b6f75"),
    ("ballast", "#8f8b83"),
    ("sleeper:concrete", "#b9b4a8"),
    ("sleeper:timber", "#6e4f33"),
    ("sleeper:steel", "#5d646b"),
    ("sleeper:composite", "#4d5a52"),
];

fn rail_color(name: &str) -> &'static str {
    RAIL_COLORS.iter().find(|(k, _)| *k == name).map_or("", |(_, v)| *v)
}
/// `C[key] || RAIL_COLORS[key]`.
fn pal(c: &Palette, key: &str) -> String {
    let v = c.get(key);
    if v.is_empty() { rail_color(key).to_string() } else { v.to_string() }
}

/// One corridor built as a railway track: its sections that carry a `track`, the rail settings and the project units.
#[derive(Clone, Debug)]
pub struct Track {
    pub id: Option<Value>,
    pub name: Option<Value>,
    pub sections: Vec<Value>,
    pub rail: Value,
    pub units: String,
}

/// `railInput(items)`: the corridors built as tracks (each section with its `track`, corridor.js).
pub fn rail_input(items: &[Value]) -> Vec<Track> {
    items
        .iter()
        .filter(|x| {
            x.get("kind").and_then(Value::as_str) == Some("corridor")
                && truthy(x.get("rail"))
                && arr(x.get("sections")).iter().filter(|s| truthy(s.get("track"))).count() >= 2
        })
        .map(|x| Track {
            id: x.get("id").cloned(),
            name: x.get("name").cloned(),
            sections: arr(x.get("sections")).iter().filter(|s| truthy(s.get("track"))).cloned().collect(),
            rail: x.get("rail").and_then(|r| r.get("rail")).cloned().unwrap_or(Value::Null),
            units: x.get("rail").and_then(|r| r.get("units")).and_then(Value::as_str).unwrap_or("").to_string(),
        })
        .collect()
}

fn nf(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

fn face(b: &mut dyn Sink, a: [f64; 3], bb: [f64; 3], c: [f64; 3], col: [f64; 3]) {
    let (ux, uy, uz) = (bb[0] - a[0], bb[1] - a[1], bb[2] - a[2]);
    let (vx, vy, vz) = (c[0] - a[0], c[1] - a[1], c[2] - a[2]);
    let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    let l = crate::js::hypot3(nx, ny, nz);
    if !(l > 1e-15) {
        return;
    }
    let n = [nx / l, ny / l, nz / l];
    let (i0, i1, i2) = (b.vert(a, n, col), b.vert(bb, n, col), b.vert(c, n, col));
    b.tri(i0, i1, i2);
}

/// `world(sec, o, z)`.
fn world(sec: &Value, o: f64, z: f64) -> [f64; 3] {
    let t = sec.get("track");
    let g = |a: &str, b: &str| nf(t.and_then(|t| t.get(a)).and_then(|p| p.get(b)));
    [g("p", "x") + g("r", "x") * o, g("p", "y") + g("r", "y") * o, nf(t.and_then(|t| t.get("z0"))) + z]
}

/// The rail's outline across (offset from the head's centre, height down from the head's top), project units: a simple I.
fn rail_outline(rail: &Value, units: &str) -> Vec<[f64; 2]> {
    let profiles = crate::rail::rail_profiles();
    let name = rail.get("rail").and_then(Value::as_str).unwrap_or("");
    let p = profiles.get(name).filter(|v| v.is_object()).or_else(|| profiles.get("60E1")).cloned().unwrap_or(Value::Null);
    let m = |k: &str| crate::rail::mm_to(nf(p.get(k)), units);
    let (h, hw, fw, ww) = (m("h"), m("head") / 2.0, m("foot") / 2.0, m("web") / 2.0);
    let (hd, fd) = (h * 0.28, h * 0.12);
    vec![
        [-hw, 0.0],
        [hw, 0.0],
        [hw, -hd],
        [ww, -hd],
        [ww, -h + fd],
        [fw, -h + fd],
        [fw, -h],
        [-fw, -h],
        [-fw, -h + fd],
        [-ww, -h + fd],
        [-ww, -hd],
        [-hw, -hd],
    ]
}

fn n_tracks(sec: &Value) -> usize {
    arr(sec.get("track").and_then(|t| t.get("shape")).and_then(|s| s.get("tracks"))).len()
}

/// `railMesh(B, tracks, L, C)` → the number of rails swept.
pub fn rail_mesh(b: &mut dyn Sink, tracks: &[Track], l: &dyn Fn(f64, f64, f64) -> [f64; 3], c: &Palette) -> usize {
    let mut n = 0;
    let col = rgb_of(&pal(c, "rail"));
    for tr in tracks {
        let Some(first) = tr.sections.first() else { continue };
        let out = rail_outline(&tr.rail, &tr.units);
        let nt = n_tracks(first);
        b.owner(Owner { kind: "alignment".into(), id: tr.id.clone(), name: tr.name.clone() });
        for k in 0..nt {
            for j in 0..2 {
                // true size: the head on the (exaggerated) track, the section's depth below it unexaggerated
                let ring = |sec: &Value| -> Vec<[f64; 3]> {
                    let r = sec
                        .get("track")
                        .and_then(|t| t.get("shape"))
                        .and_then(|s| s.get("tracks"))
                        .and_then(|t| t.get(k))
                        .and_then(|t| t.get("rails"))
                        .and_then(|t| t.get(j));
                    out.iter()
                        .map(|[o, dz]| {
                            let q = world(sec, nf(r.and_then(|r| r.get("o"))) + o, nf(r.and_then(|r| r.get("z"))));
                            let mut v = l(q[0], q[1], q[2]);
                            v[2] += dz;
                            v
                        })
                        .collect()
                };
                let mut a = ring(first);
                for sec in tr.sections.iter().skip(1) {
                    let bq = ring(sec);
                    for v in 0..out.len() {
                        let w = (v + 1) % out.len();
                        if let (Some(&av), Some(&aw), Some(&bv), Some(&bw)) = (a.get(v), a.get(w), bq.get(v), bq.get(w)) {
                            face(b, av, bw, bv, col);
                            face(b, av, aw, bw, col);
                        }
                    }
                    a = bq;
                }
                n += 1;
            }
        }
    }
    n
}

/// `ballastMesh(B, tracks, L, C)`: the ballast bed's top (toe, shoulder, the sleepers' level, shoulder, toe) between sections.
pub fn ballast_mesh(b: &mut dyn Sink, tracks: &[Track], l: &dyn Fn(f64, f64, f64) -> [f64; 3], c: &Palette) -> usize {
    let mut n = 0;
    let col = rgb_of(&pal(c, "ballast"));
    for tr in tracks {
        b.owner(Owner { kind: "alignment".into(), id: tr.id.clone(), name: tr.name.clone() });
        let line = |sec: &Value| -> Vec<[f64; 3]> {
            let top = sec.get("track").and_then(|t| t.get("shape")).and_then(|s| s.get("top"));
            let left = arr(top.and_then(|t| t.get("L")));
            let right = arr(top.and_then(|t| t.get("R")));
            left.iter()
                .rev()
                .chain(right.iter().skip(1))
                .filter(|q| q.get("code").and_then(Value::as_str) != Some("CESS"))
                .map(|q| {
                    let w = world(sec, nf(q.get("o")), nf(q.get("z")));
                    l(w[0], w[1], w[2])
                })
                .collect()
        };
        let mut a = tr.sections.first().map(line).unwrap_or_default();
        for sec in tr.sections.iter().skip(1) {
            let bq = line(sec);
            if bq.len() != a.len() {
                a = bq;
                continue;
            }
            for v in 0..a.len().saturating_sub(1) {
                if let (Some(&a0), Some(&a1), Some(&b0), Some(&b1)) = (a.get(v), a.get(v + 1), bq.get(v), bq.get(v + 1)) {
                    face(b, a0, a1, b1, col);
                    face(b, a0, b1, b0, col);
                }
            }
            a = bq;
            n += 1;
        }
    }
    n
}

/// `boxProto()`: a unit box: x, y in −0.5 … 0.5, z in 0 … 1, a face's own normals.
pub fn box_proto() -> Proto {
    let mut pos: Vec<f32> = Vec::new();
    let mut nor: Vec<f32> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let (a, b) = (-0.5f32, 0.5f32);
    let mut quad = |n: [f32; 3], pts: [[f32; 3]; 4]| {
        let base = (pos.len() / 3) as u32;
        for p in pts {
            pos.extend_from_slice(&p);
            nor.extend_from_slice(&n);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    quad([0.0, 0.0, 1.0], [[a, a, 1.0], [b, a, 1.0], [b, b, 1.0], [a, b, 1.0]]);
    quad([0.0, 0.0, -1.0], [[a, a, 0.0], [a, b, 0.0], [b, b, 0.0], [b, a, 0.0]]);
    quad([1.0, 0.0, 0.0], [[b, a, 0.0], [b, b, 0.0], [b, b, 1.0], [b, a, 1.0]]);
    quad([-1.0, 0.0, 0.0], [[a, a, 0.0], [a, a, 1.0], [a, b, 1.0], [a, b, 0.0]]);
    quad([0.0, 1.0, 0.0], [[a, b, 0.0], [a, b, 1.0], [b, b, 1.0], [b, b, 0.0]]);
    quad([0.0, -1.0, 0.0], [[a, a, 0.0], [b, a, 0.0], [b, a, 1.0], [a, a, 1.0]]);
    Proto { positions: pos, normals: nor, indices: idx }
}

/// `rotateQ(q, v)`: a point rotated by the quaternion (x, y, z, w).
pub fn rotate_q(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let [x, y, z, w] = q;
    let [vx, vy, vz] = v;
    let (tx, ty, tz) = (2.0 * (y * vz - z * vy), 2.0 * (z * vx - x * vz), 2.0 * (x * vy - y * vx));
    [vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz), vz + w * tz + (x * ty - y * tx)]
}

#[derive(Clone, Copy)]
struct Stn {
    x: f64,
    y: f64,
    z: f64,
    dir: f64,
    roll: f64,
}

/// `sleeperInstances(tracks, L, C, { name, max })` → one instance set, or `None` when no sleeper was made.
pub fn sleeper_instances(tracks: &[Track], l: &dyn Fn(f64, f64, f64) -> [f64; 3], c: &Palette, name: &str, max: usize) -> Option<PlantSet> {
    let (mut at, mut size, mut rot, mut colors): (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut owners: Vec<Owner> = Vec::new();
    let mut inst_owner: Vec<u32> = Vec::new();
    for tr in tracks {
        let Some(first) = tr.sections.first() else { continue };
        let sl = tr.rail.get("sleeper");
        let material = sl.and_then(|s| s.get("material")).and_then(Value::as_str).unwrap_or("undefined");
        let key = format!("sleeper:{material}");
        let hex = {
            let v = pal(c, &key);
            if v.is_empty() { pal(c, "sleeper:concrete") } else { v }
        };
        let col = rgb_of(&hex);
        let (spacing, width, length, depth) = (
            nf(sl.and_then(|s| s.get("spacing"))),
            nf(sl.and_then(|s| s.get("width"))),
            nf(sl.and_then(|s| s.get("length"))),
            nf(sl.and_then(|s| s.get("depth"))),
        );
        owners.push(Owner { kind: "alignment".into(), id: tr.id.clone(), name: tr.name.clone() });
        let oi = (owners.len() - 1) as u32;
        for k in 0..n_tracks(first) {
            // the track's centre at every section: position, the sleeper's bottom (middle), heading and roll; then a sleeper every spacing
            let p: Vec<Stn> = tr
                .sections
                .iter()
                .map(|sec| {
                    let tk = sec.get("track").and_then(|t| t.get("shape")).and_then(|s| s.get("tracks")).and_then(|t| t.get(k));
                    let sz = |i: usize| nf(tk.and_then(|t| t.get("sleeper")).and_then(|s| s.get(i)).and_then(|s| s.get("z")));
                    let top = (sz(0) + sz(1)) / 2.0;
                    let w = world(sec, nf(tk.and_then(|t| t.get("c"))), top);
                    let r = sec.get("track").and_then(|t| t.get("r"));
                    Stn {
                        x: w[0],
                        y: w[1],
                        z: w[2],
                        dir: nf(r.and_then(|r| r.get("x"))).jatan2(-nf(r.and_then(|r| r.get("y")))),
                        roll: (-nf(tk.and_then(|t| t.get("slope")))).jatan(),
                    }
                })
                .collect();
            let mut cum = vec![0.0f64];
            for i in 1..p.len() {
                let (Some(a), Some(b), Some(&prev)) = (p.get(i), p.get(i - 1), cum.last()) else { continue };
                cum.push(prev + (a.x - b.x).hypot2(a.y - b.y));
            }
            let len = cum.last().copied().unwrap_or(0.0);
            let count = ((len / spacing + 1e-9).floor() + 1.0).max(0.0);
            let count = if count.is_finite() { count as usize } else { 0 };
            let mut i = 1usize;
            let mut m = 0usize;
            while m < count && inst_owner.len() < max {
                let d = m as f64 * spacing;
                while i + 1 < p.len() && cum.get(i).copied().unwrap_or(f64::INFINITY) < d {
                    i += 1;
                }
                let (Some(&a), Some(&bq)) = (p.get(i.wrapping_sub(1)), p.get(i)) else { break };
                let (ci, ci0) = (cum.get(i).copied().unwrap_or(0.0), cum.get(i - 1).copied().unwrap_or(0.0));
                let f = if ci > ci0 { ((d - ci0) / (ci - ci0)).clamp(0.0, 1.0) } else { 0.0 };
                let lerp = |u: f64, v: f64| u + (v - u) * f;
                let mut dd = bq.dir - a.dir;
                dd = dd.jsin().jatan2(dd.jcos());
                let psi = a.dir + dd * f;
                let phi = lerp(a.roll, bq.roll);
                let mut bpos = l(lerp(a.x, bq.x), lerp(a.y, bq.y), lerp(a.z, bq.z));
                bpos[2] -= depth;
                at.extend_from_slice(&bpos);
                size.extend_from_slice(&[width, length, depth]);
                let (cz, sz, cx, sx) = ((psi / 2.0).jcos(), (psi / 2.0).jsin(), (phi / 2.0).jcos(), (phi / 2.0).jsin());
                rot.extend_from_slice(&[cz * sx, sz * sx, sz * cx, cz * cx]);
                colors.extend_from_slice(&col);
                inst_owner.push(oi);
                m += 1;
            }
        }
    }
    if inst_owner.is_empty() {
        return None;
    }
    let f = |v: &[f64]| -> Vec<f32> { v.iter().map(|x| *x as f32).collect() };
    Some(PlantSet {
        key: "sleepers".into(),
        shape: "box".into(),
        name: name.into(),
        at: f(&at),
        size: f(&size),
        colors: f(&colors),
        owners,
        count: inst_owner.len(),
        inst_owner,
        proto: Arc::new(box_proto()),
        rot: Some(f(&rot)),
    })
}
