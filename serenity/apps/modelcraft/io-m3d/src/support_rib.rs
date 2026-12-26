//! support-rib.js (0.13 MW.111) — Support rib: a thin wall that stands on the bed under a tilted part, stops a gap
//! below its underside and touches it at a row of small teeth, so it snaps off after printing. No boolean: each rib is
//! one closed prism built from its own polygons. Millimetres, Z up; triangles wound counter-clockwise seen from outside.

use crate::print_geom::{TriMesh, ray_nearest, tri_mesh};
use crate::print3d::Mesh;
use cc_m3d::js::{hypot3, max, min, round};
use cc_m3d::jsmath::JsMath;
use std::collections::HashMap;

pub type P3 = [f64; 3];
pub type Tri = [P3; 3];

/// mm a tooth reaches into the part, so the slicer joins it
pub const TOOTH_REACH: f64 = 0.05;
pub const MAX_TRIS: usize = 200_000;

/// The line of a rib in plan: o + s·u, from..to the extent of the solid along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub o: [f64; 2],
    pub u: [f64; 2],
    pub from: f64,
    pub to: f64,
}

/// `ribLine(tris, {direction, shift})`: direction 'long' (the principal direction of the plan shadow), 'x' or 'y'.
pub fn rib_line(tris: &[Tri], direction: &str, shift: f64) -> Line {
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for t in tris {
        for p in t {
            if p[0] < x0 {
                x0 = p[0];
            }
            if p[0] > x1 {
                x1 = p[0];
            }
            if p[1] < y0 {
                y0 = p[1];
            }
            if p[1] > y1 {
                y1 = p[1];
            }
        }
    }
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let mut u = [1.0, 0.0];
    if direction == "y" {
        u = [0.0, 1.0];
    } else if direction == "long" {
        // the distinct vertices (a corner shared by six triangles counts once; the last one seen is kept), in first-seen order
        let mut at: HashMap<(i64, i64), usize> = HashMap::new();
        let mut seen: Vec<P3> = Vec::new();
        for t in tris {
            for p in t {
                let k = (round(p[0] * 1e4) as i64, round(p[1] * 1e4) as i64);
                match at.get(&k) {
                    Some(&i) => seen[i] = *p,
                    None => {
                        at.insert(k, seen.len());
                        seen.push(*p);
                    }
                }
            }
        }
        let n = seen.len() as f64;
        let (mut mx, mut my) = (0.0, 0.0);
        for p in &seen {
            mx += p[0];
            my += p[1];
        }
        mx /= n;
        my /= n;
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for p in &seen {
            let (dx, dy) = (p[0] - mx, p[1] - my);
            a += dx * dx;
            b += dy * dy;
            c += dx * dy;
        }
        let scale = max(max(a, b), 1e-30);
        if c.abs() > 1e-9 * scale || (a - b).abs() > 1e-9 * scale {
            let th = 0.5 * (2.0 * c).jatan2(a - b);
            u = [th.jcos(), th.jsin()];
            if u[0].abs() < 1e-12 {
                u[0] = 0.0;
            }
            if u[1].abs() < 1e-12 {
                u[1] = 0.0;
            }
        }
        if u[0] < 0.0 || (u[0] == 0.0 && u[1] < 0.0) {
            u = [-u[0], -u[1]];
        }
    }
    let g = |v: f64| round(v * 1e3) / 1e3;
    let o = [g(cx - u[1] * shift), g(cy + u[0] * shift)];
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for t in tris {
        for p in t {
            let s = (p[0] - o[0]) * u[0] + (p[1] - o[1]) * u[1];
            if s < lo {
                lo = s;
            }
            if s > hi {
                hi = s;
            }
        }
    }
    Line { o, u, from: lo, to: hi }
}

/// `meshOf(tris)`: a printer mesh with three own corners per triangle.
pub fn mesh_of(tris: &[Tri]) -> Mesh {
    let mut positions = Vec::with_capacity(tris.len() * 9);
    for t in tris {
        for p in t {
            positions.extend_from_slice(p);
        }
    }
    Mesh { positions, indices: (0..(tris.len() * 3) as u32).collect(), colors: None, degenerate: 0.0 }
}

/// One span of the underside along the line: samples s and the underside z there.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub s: Vec<f64>,
    pub z: Vec<f64>,
}
/// What `ribProfile` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub line: Line,
    pub bed_z: f64,
    pub step: f64,
    pub spans: Vec<Span>,
}
/// The options of `ribProfile`.
#[derive(Clone, Copy, Debug)]
pub struct ProfileOpts {
    pub step: f64,
    pub bed_z: Option<f64>,
    pub gap: f64,
    pub foot_height: f64,
    pub min_len: f64,
}
impl Default for ProfileOpts {
    fn default() -> Self {
        Self { step: 0.5, bed_z: None, gap: 0.2, foot_height: 0.4, min_len: 2.0 }
    }
}

/// `ribProfile(T, line, opts)`: at every `step` a ray straight up from below the bed gives the underside z; samples
/// that miss the solid, or stand on the bed, split the line into spans.
pub fn rib_profile(t: &TriMesh, line: &Line, o: &ProfileOpts) -> Profile {
    let (fh, bed) = (o.foot_height, o.bed_z.unwrap_or(t.lo[2]));
    let z0 = min(t.lo[2], bed) - 1.0;
    let min_h = fh + 2.0 * o.gap;
    let len = line.to - line.from;
    let n = max(1.0, (len / o.step - 1e-9).ceil());
    let mut spans: Vec<Span> = Vec::new();
    let mut cur = false;
    let mut i = 0.0;
    while i <= n {
        let s = if i == n { line.to } else { line.from + (len * i) / n };
        let d = ray_nearest(t, [line.o[0] + line.u[0] * s, line.o[1] + line.u[1] * s, z0], [0.0, 0.0, 1.0], 0.0, f64::INFINITY, None, None);
        let z = if d < 0.0 { f64::NAN } else { z0 + d };
        if d >= 0.0 && z - bed >= min_h {
            if !cur {
                spans.push(Span { s: vec![], z: vec![] });
                cur = true;
            }
            if let Some(sp) = spans.last_mut() {
                sp.s.push(s);
                sp.z.push(z);
            }
        } else {
            cur = false;
        }
        i += 1.0;
    }
    spans.retain(|sp| sp.s.len() >= 2 && sp.s[sp.s.len() - 1] - sp.s[0] >= o.min_len);
    Profile { line: *line, bed_z: bed, step: o.step, spans }
}

/// Douglas–Peucker on [s, z, tooth] points, ends kept.
fn simplify(pts: &[[f64; 3]], tol: f64) -> Vec<[f64; 3]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut st = vec![(0usize, pts.len() - 1)];
    while let Some((a, b)) = st.pop() {
        let (mut worst, mut wd) = (None, tol);
        let (ax, az) = (pts[a][0], pts[a][1]);
        let (dx, dz) = (pts[b][0] - ax, pts[b][1] - az);
        let l = {
            let h = cc_m3d::js::hypot2(dx, dz);
            if h == 0.0 { 1e-30 } else { h }
        };
        for i in a + 1..b {
            let d = ((pts[i][0] - ax) * dz - (pts[i][1] - az) * dx).abs() / l;
            if d > wd {
                wd = d;
                worst = Some(i);
            }
        }
        if let Some(w) = worst {
            keep[w] = true;
            st.push((a, w));
            st.push((w, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// The underside at s along a span (linear between samples).
pub fn lerp_at(sp: &Span, s: f64) -> f64 {
    let (ss, zz) = (&sp.s, &sp.z);
    let (mut lo, mut hi) = (0usize, ss.len() - 1);
    if s <= ss[0] {
        return zz[0];
    }
    if s >= ss[hi] {
        return zz[hi];
    }
    while hi - lo > 1 {
        let m = (lo + hi) >> 1;
        if ss[m] <= s {
            lo = m;
        } else {
            hi = m;
        }
    }
    let f = (s - ss[lo]) / (ss[hi] - ss[lo]);
    zz[lo] + (zz[hi] - zz[lo]) * f
}

/// What `wallTop` gives: the top line [[s, z]…] left to right (a jump = two points with the same s), the tooth count.
#[derive(Clone, Debug, PartialEq)]
pub struct WallTop {
    pub top: Vec<[f64; 2]>,
    pub teeth: f64,
    pub from: f64,
    pub to: f64,
}

/// `wallTop(sp, {gap, tooth: {width, every}, simplifyTol})`.
pub fn wall_top(sp: &Span, gap: f64, tooth_width: f64, tooth_every: f64, simplify_tol: f64) -> WallTop {
    let (s0, s1) = (sp.s[0], sp.s[sp.s.len() - 1]);
    let l = s1 - s0;
    let w = min(tooth_width, l);
    let every = max(tooth_every, 1e-6);
    let mut centres = Vec::new();
    let k = (l / every + 1e-9).floor();
    let mut i = 0.0;
    while i <= k {
        centres.push(s0 + i * every);
        i += 1.0;
    }
    if l - k * every >= w - 1e-9 && l - k * every > 1e-9 {
        centres.push(s1);
    }
    let mut iv: Vec<[f64; 2]> = Vec::new();
    for c in centres {
        let (mut a, mut b) = (c - w / 2.0, c + w / 2.0);
        if a < s0 {
            a = s0;
            b = s0 + w;
        }
        if b > s1 {
            b = s1;
            a = s1 - w;
        }
        match iv.last_mut() {
            Some(last) if a <= last[1] + 1e-9 => last[1] = max(last[1], b),
            _ => iv.push([a, b]),
        }
    }
    let mut xs: Vec<f64> = sp.s.clone();
    for [a, b] in &iv {
        xs.push(*a);
        xs.push(*b);
    }
    xs.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    xs.dedup();
    let in_tooth = |s: f64| iv.iter().any(|[a, b]| s > a + 1e-12 && s < b - 1e-12);
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for i in 0..xs.len() {
        let (s, u) = (xs[i], lerp_at(sp, xs[i]));
        let before = if i > 0 { Some(in_tooth((xs[i - 1] + s) / 2.0)) } else { None };
        let after = if i < xs.len() - 1 { Some(in_tooth((s + xs[i + 1]) / 2.0)) } else { None };
        let lvl = |t: bool| u + if t { TOOTH_REACH } else { -gap };
        let flag = |t: bool| if t { 1.0 } else { 0.0 };
        match (before, after) {
            (None, Some(a)) => pts.push([s, lvl(a), flag(a)]),
            (None, None) => pts.push([s, lvl(false), 0.0]),
            (Some(b), None) => pts.push([s, lvl(b), flag(b)]),
            (Some(b), Some(a)) if b == a => pts.push([s, lvl(b), flag(b)]),
            (Some(b), Some(a)) => {
                pts.push([s, lvl(b), flag(b)]);
                pts.push([s, lvl(a), flag(a)]);
            }
        }
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut run: Vec<[f64; 3]> = Vec::new();
    for i in 0..pts.len() {
        run.push(pts[i]);
        if i + 1 < pts.len() && pts[i + 1][0] == pts[i][0] {
            out.extend(simplify(&run, simplify_tol).iter().map(|p| [p[0], p[1]]));
            run.clear();
        }
    }
    out.extend(simplify(&run, simplify_tol).iter().map(|p| [p[0], p[1]]));
    WallTop { top: out, teeth: iv.len() as f64, from: s0, to: s1 }
}

/// The options of `ribSolid`.
#[derive(Clone, Copy, Debug)]
pub struct SolidOpts {
    pub thickness: f64,
    pub gap: f64,
    pub tooth_width: f64,
    pub tooth_every: f64,
    pub foot_width: f64,
    pub foot_height: f64,
}
impl Default for SolidOpts {
    fn default() -> Self {
        Self { thickness: 0.8, gap: 0.2, tooth_width: 0.6, tooth_every: 5.0, foot_width: 4.0, foot_height: 0.4 }
    }
}
/// What `ribSolid` says about a rib.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibStats {
    pub length: f64,
    pub height: f64,
    pub volume: f64,
    pub teeth: f64,
    pub spans: f64,
}

fn cross3(a: P3, b: P3, c: P3) -> P3 {
    let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

/// `ribSolid(profile, opts)`: one closed solid for all spans; `Err('flat' | 'too-fine')`.
pub fn rib_solid(profile: &Profile, o: &SolidOpts) -> Result<(Vec<Tri>, RibStats), &'static str> {
    let (tw, every, fw, fh, thickness, gap) = (o.tooth_width, o.tooth_every, o.foot_width, o.foot_height, o.thickness, o.gap);
    let has_foot = fw > thickness + 1e-9 && fh > 0.0;
    let (line, bed_z) = (&profile.line, profile.bed_z);
    let ([ox, oy], [ux, uy]) = (line.o, line.u);
    let (nx, ny) = (-uy, ux);
    let w = |s: f64, y: f64, z: f64| -> P3 { [ox + ux * s + nx * y, oy + uy * s + ny * y, z] };
    let mut tris: Vec<Tri> = Vec::new();
    let (mut teeth, mut length, mut height, mut nspans) = (0.0, 0.0, 0.0f64, 0.0);
    let poly = |tris: &mut Vec<Tri>, pts: &[P3], want: P3| {
        let q: Vec<P3> = pts.iter().map(|p| w(p[0], p[1], p[2] + bed_z)).collect();
        let n = q.len();
        let want_w = [want[0] * ux + want[1] * nx, want[0] * uy + want[1] * ny, want[2]];
        for a in 0..n {
            let mut f: Vec<Tri> = Vec::new();
            let mut good = true;
            let mut i = 1;
            while i + 1 < n && good {
                let (pa, pb, pc) = (q[a], q[(a + i) % n], q[(a + i + 1) % n]);
                let c = cross3(pa, pb, pc);
                if hypot3(c[0], c[1], c[2]) < 1e-12 {
                    good = false;
                } else {
                    f.push(if c[0] * want_w[0] + c[1] * want_w[1] + c[2] * want_w[2] >= 0.0 { [pa, pb, pc] } else { [pa, pc, pb] });
                }
                i += 1;
            }
            if good {
                tris.extend(f);
                return;
            }
        }
    };
    for sp in &profile.spans {
        let wt = wall_top(sp, gap, tw, every, 0.01);
        nspans += 1.0;
        teeth += wt.teeth;
        length += wt.to - wt.from;
        for i in 0..sp.s.len() {
            height = max(height, sp.z[i] - gap - bed_z);
        }
        let top: Vec<[f64; 2]> = wt.top.iter().map(|[s, z]| [*s, z - bed_z]).collect();
        let (t2, f2) = (thickness / 2.0, fw / 2.0);
        let zb = if has_foot { fh } else { 0.0 };
        let mut xs: Vec<f64> = Vec::new();
        for p in &top {
            if !xs.contains(&p[0]) {
                xs.push(p[0]);
            }
        }
        let first = |x: f64| top.iter().find(|p| p[0] == x).map_or(f64::NAN, |p| p[1]);
        let last = |x: f64| top.iter().rev().find(|p| p[0] == x).map_or(f64::NAN, |p| p[1]);
        for sgn in [-1.0f64, 1.0] {
            let y = sgn * t2;
            for i in 0..xs.len().saturating_sub(1) {
                let (xa, xb) = (xs[i], xs[i + 1]);
                let (za, zr) = (last(xa), first(xb));
                let (prev, next) = (first(xa), last(xb));
                let mut right: Vec<P3> = vec![[xb, y, zr]];
                if next < zr {
                    right.push([xb, y, next]);
                }
                right.sort_by(|p, q| (p[2] - q[2]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
                let mut left: Vec<P3> = vec![[xa, y, za]];
                if prev < za {
                    left.push([xa, y, prev]);
                }
                left.sort_by(|p, q| (q[2] - p[2]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
                let mut pts: Vec<P3> = vec![[xa, y, zb], [xb, y, zb]];
                pts.extend(right.into_iter().filter(|p| p[2] > zb));
                pts.extend(left.into_iter().filter(|p| p[2] > zb));
                poly(&mut tris, &pts, [0.0, sgn, 0.0]);
            }
        }
        for i in 0..top.len().saturating_sub(1) {
            let ([sa, za], [sb, zb2]) = (top[i], top[i + 1]);
            if sa == sb {
                if zb2 != za {
                    poly(
                        &mut tris,
                        &[[sa, -t2, za], [sa, t2, za], [sa, t2, zb2], [sa, -t2, zb2]],
                        [if zb2 > za { -1.0 } else { 1.0 }, 0.0, 0.0],
                    );
                }
                continue;
            }
            poly(&mut tris, &[[sa, -t2, za], [sa, t2, za], [sb, t2, zb2], [sb, -t2, zb2]], [-(zb2 - za), 0.0, sb - sa]);
        }
        if has_foot {
            for i in 0..xs.len().saturating_sub(1) {
                let (xa, xb) = (xs[i], xs[i + 1]);
                poly(&mut tris, &[[xa, -f2, 0.0], [xb, -f2, 0.0], [xb, f2, 0.0], [xa, f2, 0.0]], [0.0, 0.0, -1.0]);
                poly(&mut tris, &[[xa, -f2, 0.0], [xb, -f2, 0.0], [xb, -f2, fh], [xa, -f2, fh]], [0.0, -1.0, 0.0]);
                poly(&mut tris, &[[xa, f2, 0.0], [xb, f2, 0.0], [xb, f2, fh], [xa, f2, fh]], [0.0, 1.0, 0.0]);
                poly(&mut tris, &[[xa, -f2, fh], [xb, -f2, fh], [xb, -t2, fh], [xa, -t2, fh]], [0.0, 0.0, 1.0]);
                poly(&mut tris, &[[xa, t2, fh], [xb, t2, fh], [xb, f2, fh], [xa, f2, fh]], [0.0, 0.0, 1.0]);
            }
        } else {
            for i in 0..xs.len().saturating_sub(1) {
                poly(&mut tris, &[[xs[i], -t2, 0.0], [xs[i + 1], -t2, 0.0], [xs[i + 1], t2, 0.0], [xs[i], t2, 0.0]], [0.0, 0.0, -1.0]);
            }
        }
        let ends = [(xs[0], -1.0, top[0][1]), (xs[xs.len() - 1], 1.0, top[top.len() - 1][1])];
        for (s, dir, zt) in ends {
            if has_foot {
                let (a, b, c, d) = ([s, -f2, 0.0], [s, f2, 0.0], [s, f2, fh], [s, t2, fh]);
                let (e, f, g, h) = ([s, t2, zt], [s, -t2, zt], [s, -t2, fh], [s, -f2, fh]);
                for tr in [[a, b, d], [a, d, g], [a, g, h], [b, c, d], [g, d, e], [g, e, f]] {
                    poly(&mut tris, &tr, [dir, 0.0, 0.0]);
                }
            } else {
                poly(&mut tris, &[[s, -t2, 0.0], [s, t2, 0.0], [s, t2, zt], [s, -t2, zt]], [dir, 0.0, 0.0]);
            }
        }
        if tris.len() > MAX_TRIS {
            return Err("too-fine");
        }
    }
    if nspans == 0.0 {
        return Err("flat");
    }
    let mut volume = 0.0;
    for [a, b, c] in &tris {
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
    }
    Ok((tris, RibStats { length, height, volume, teeth, spans: nspans }))
}

/// Is every directed edge used exactly once and matched by its reverse?
pub fn closed_tris(tris: &[Tri]) -> bool {
    type K = (i64, i64, i64);
    let key = |p: &P3| -> K { (round(p[0] * 1e5) as i64, round(p[1] * 1e5) as i64, round(p[2] * 1e5) as i64) };
    let mut e: HashMap<(K, K), i32> = HashMap::new();
    for [a, b, c] in tris {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            *e.entry((key(p), key(q))).or_insert(0) += 1;
        }
    }
    e.iter().all(|((p, q), n)| *n == 1 && e.get(&(*q, *p)) == Some(&1))
}

/// The options of `ribs`.
#[derive(Clone, Debug)]
pub struct RibsOpts {
    pub direction: String,
    pub shift: f64,
    pub count: f64,
    pub spacing: f64,
    pub bed_z: Option<f64>,
    pub step: f64,
    pub solid: SolidOpts,
}
impl Default for RibsOpts {
    fn default() -> Self {
        Self { direction: "long".into(), shift: 0.0, count: 1.0, spacing: 10.0, bed_z: None, step: 0.5, solid: SolidOpts::default() }
    }
}
/// One rib of `ribs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Rib {
    pub tris: Vec<Tri>,
    pub stats: RibStats,
    pub line: Line,
}
/// The totals of `ribs`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Totals {
    pub length: f64,
    pub height: f64,
    pub volume: f64,
    pub teeth: f64,
    pub spans: f64,
    pub ribs: f64,
}

/// `ribs(tris, opts)`: `Err('not-solid' | 'too-fine' | 'flat')`.
pub fn ribs(tris: &[Tri], o: &RibsOpts) -> Result<(Vec<Rib>, Totals), &'static str> {
    if tris.is_empty() || !closed_tris(tris) {
        return Err("not-solid");
    }
    if tris.len() > MAX_TRIS {
        return Err("too-fine");
    }
    let t = tri_mesh(&mesh_of(tris));
    let mut out: Vec<Rib> = Vec::new();
    let mut tot = Totals::default();
    let mut code = "flat";
    let mut k = 0.0;
    while k < o.count {
        let line = rib_line(tris, &o.direction, o.shift + (k - (o.count - 1.0) / 2.0) * o.spacing);
        let prof = rib_profile(
            &t,
            &line,
            &ProfileOpts { step: o.step, bed_z: o.bed_z, gap: o.solid.gap, foot_height: o.solid.foot_height, min_len: 2.0 },
        );
        match rib_solid(&prof, &o.solid) {
            Err(c) => {
                if c != "flat" {
                    code = c;
                }
            }
            Ok((tr, st)) => {
                tot.length += st.length;
                tot.height = max(tot.height, st.height);
                tot.volume += st.volume;
                tot.teeth += st.teeth;
                tot.spans += st.spans;
                tot.ribs += 1.0;
                out.push(Rib { tris: tr, stats: st, line });
            }
        }
        k += 1.0;
    }
    if out.is_empty() {
        return Err(code);
    }
    Ok((out, tot))
}
