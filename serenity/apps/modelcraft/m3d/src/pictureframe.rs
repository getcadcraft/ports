//! picture-frame-solid.js (0.14 MW.463) — a frame for a picture of a typed size: a moulding section (nine profiles, five
//! outer edges) swept round an outline (rectangle, rounded rectangle, arch, oval) with a rabbet at the back for glass,
//! mat and backing. Lengths in millimetres, z up, the back on z = 0. Ported from `modelcraft-v0.14.0`; the tabs, the
//! hanging slot, the turn buttons (0.17) and splitFrame need the join/cut booleans (`BoolOps`; refused with code cut without them).
//! The 0.15 to 0.17 options that `FrameOpts` does not carry (deep, edge size, twin, two keyholes, buttons and their play) are in `Extra`.

use crate::error::{Error, Res};
use crate::gridbin::BoolOps;
use crate::js;

pub const MAX_TRIS: usize = 100_000;
pub const GROUP_MAX_TRIS: usize = 8000;
pub const PROFILES: &[&str] = &["flat", "bevel", "cove", "ogee", "round", "step", "scoop", "reverse", "bead2"];
pub const EDGES: &[&str] = &["square", "chamfer", "round", "bead", "step"];
pub const OUTLINES: &[&str] = &["rect", "rounded", "arch", "oval"];
pub const LIP_T: f64 = 1.2;
const TAU: f64 = core::f64::consts::TAU;
type P2 = [f64; 2];
type Tri = [[f64; 3]; 3];

fn refuse(code: &str, msg: &str) -> Error {
    Error::Msg(format!("{code}: {msg}"))
}

pub fn paper_size(name: &str) -> Option<[f64; 2]> {
    Some(match name {
        "A6" => [105.0, 148.0],
        "A5" => [148.0, 210.0],
        "A4" => [210.0, 297.0],
        "A3" => [297.0, 420.0],
        "4x6" => [101.6, 152.4],
        "5x7" => [127.0, 177.8],
        "8x10" => [203.2, 254.0],
        _ => return None,
    })
}

fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, n: usize) -> Vec<P2> {
    (0..=n)
        .map(|i| {
            let a = ((a0 + (a1 - a0) * i as f64 / n as f64) * core::f64::consts::PI) / 180.0;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect()
}
fn f_curve(f: impl Fn(f64) -> f64, n: usize) -> Vec<P2> {
    (0..=n)
        .map(|i| {
            let x = i as f64 / n as f64;
            [x, f(x)]
        })
        .collect()
}

/// The nine profiles: polylines in a unit box, x = 0 at the window going out to 1, y = 0 low to 1 high.
pub fn profile_unit(kind: &str) -> Res<Vec<P2>> {
    Ok(match kind {
        "flat" => vec![[0.0, 1.0], [1.0, 1.0]],
        "bevel" => vec![[0.0, 0.0], [1.0, 1.0]],
        "reverse" => vec![[0.0, 1.0], [1.0, 0.15]],
        "cove" => f_curve(|x| 1.0 - (1.0 - x * x).max(0.0).sqrt(), 16).into_iter().map(|[x, y]| [x, y.min(1.0)]).collect(),
        "ogee" => f_curve(|x| x * x * (3.0 - 2.0 * x), 16),
        "round" => f_curve(|x| 0.15 + 0.85 * (1.0 - (2.0 * x - 1.0) * (2.0 * x - 1.0)).max(0.0).sqrt(), 20),
        "step" => vec![[0.0, 0.35], [0.33, 0.35], [0.33, 0.7], [0.66, 0.7], [0.66, 1.0], [1.0, 1.0]],
        "scoop" => vec![
            [0.0, 0.75],
            [0.07, 0.35],
            [0.2, 0.1],
            [0.4, 0.08],
            [0.55, 0.2],
            [0.66, 0.5],
            [0.7, 0.8],
            [0.6, 0.9],
            [0.74, 1.0],
            [1.0, 1.0],
        ],
        "bead2" => {
            let b1 = arc(0.25, 0.45, 0.23, 200.0, -20.0, 14);
            let b2 = arc(0.75, 0.45, 0.23, 200.0, -20.0, 14);
            let mut raw: Vec<P2> = vec![[0.0, 0.3]];
            raw.extend(b1.iter().take(15).map(|p| [p[0], p[1] + 0.3]));
            raw.push([0.5, 0.3]);
            raw.extend(b2.iter().take(15).map(|p| [p[0], p[1] + 0.3]));
            raw.push([1.0, 0.3]);
            let mut out: Vec<P2> = Vec::new();
            for p in raw {
                if out.last().is_none_or(|q| (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-9) {
                    out.push(p);
                }
            }
            out
        }
        _ => return Err(refuse("profile", &format!("unknown profile {kind}"))),
    })
}

fn seg_len(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn trim_end(path: &[P2], c: f64) -> Vec<P2> {
    let mut left = c;
    let mut out = path.to_vec();
    while out.len() > 1 {
        let Some(a) = out.get(out.len() - 2).copied() else { break };
        let Some(b) = out.last().copied() else { break };
        let l = seg_len(a, b);
        if l > left + 1e-9 {
            let k = left / l;
            if let Some(last) = out.last_mut() {
                *last = [b[0] + (a[0] - b[0]) * k, b[1] + (a[1] - b[1]) * k];
            }
            return out;
        }
        left -= l;
        out.pop();
    }
    out
}
fn seg_cross(p1: P2, p2: P2, p3: P2, p4: P2) -> bool {
    let d = |a: P2, b: P2, c: P2| (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0]);
    let (d1, d2, d3, d4, e) = (d(p3, p4, p1), d(p3, p4, p2), d(p1, p2, p3), d(p1, p2, p4), 1e-9);
    ((d1 > e && d2 < -e) || (d1 < -e && d2 > e)) && ((d3 > e && d4 < -e) || (d3 < -e && d4 > e))
}
pub fn simple_polygon(p: &[P2]) -> bool {
    let n = p.len();
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if seg_cross(p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]) {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Debug)]
pub struct FrameOpts {
    pub pic_w: f64,
    pub pic_h: f64,
    pub mould_w: f64,
    pub mould_h: f64,
    pub glass_t: f64,
    pub mat_t: f64,
    pub back_t: f64,
    pub lip: f64,
    pub clear: f64,
    pub max_overhang: f64,
    pub profile: String,
    pub edge: String,
    pub outline: String,
    pub corner_r: f64,
    pub n: usize,
    pub tabs: f64,
    pub hang: bool,
}
impl Default for FrameOpts {
    fn default() -> Self {
        FrameOpts {
            pic_w: 100.0,
            pic_h: 150.0,
            mould_w: 20.0,
            mould_h: 12.0,
            glass_t: 2.0,
            mat_t: 0.0,
            back_t: 3.0,
            lip: 5.0,
            clear: 0.5,
            max_overhang: 45.0,
            profile: "ogee".into(),
            edge: "round".into(),
            outline: "rect".into(),
            corner_r: 10.0,
            n: 12,
            tabs: 0.0,
            hang: false,
        }
    }
}

/// The options 0.15 to 0.17 added to `frameSolid(o)`: a deeper rabbet (`deep`), the size of the outer edge treatment, the side-by-side
/// layout's wider limit (`twin`), the hangers (`none`, `middle`, `two`; None = `hang` of `FrameOpts`), turn buttons instead of recesses
/// (`buttons`, with `play` round the pin, 0.3 when None) and whether the frame is to be split (`split`, which keeps buttons off the cuts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    pub deep: bool,
    pub edge_size: Option<f64>,
    pub twin: bool,
    pub hangers: Option<String>,
    pub buttons: bool,
    pub play: Option<f64>,
    pub split: bool,
}
pub const HANGERS: &[&str] = &["none", "middle", "two"];
/// `BUTTON`: a turn button's sizes.
pub struct Button17 {
    pub w: f64,
    pub len: f64,
    pub t: f64,
    pub pin_r: f64,
    pub head_t: f64,
    pub head_over: f64,
    pub wall: f64,
    pub play_min: f64,
    pub play_max: f64,
}
pub const BUTTON: Button17 =
    Button17 { w: 6.0, len: 18.0, t: 2.0, pin_r: 1.2, head_t: 0.8, head_over: 0.5, wall: 1.2, play_min: 0.1, play_max: 0.5 };
/// `buttonsFit(o)`: is the back wide enough for a turn button?
pub fn buttons_fit(o: &FrameOpts) -> bool {
    o.mould_w - (o.lip + o.clear) >= BUTTON.w + 0.5
}
fn with_buttons(o: &FrameOpts, x: &Extra) -> bool {
    x.buttons && o.tabs > 0.0 && buttons_fit(o)
}

fn check(o: &FrameOpts, x: &Extra) -> Res<()> {
    let max_w = if x.twin { 2100.0 } else { 1000.0 };
    if !(o.pic_w >= 10.0 && o.pic_w <= max_w && o.pic_h >= 10.0 && o.pic_h <= 1000.0) {
        return Err(refuse("size", "the picture must be 10 to 1000 mm each way"));
    }
    if !(o.mould_w > 0.0) || !(o.mould_h > 0.0) {
        return Err(refuse("profile", "the moulding width and height must be above zero"));
    }
    if !PROFILES.contains(&o.profile.as_str()) {
        return Err(refuse("profile", &format!("unknown profile {}", o.profile)));
    }
    if !EDGES.contains(&o.edge.as_str()) {
        return Err(refuse("profile", &format!("unknown edge {}", o.edge)));
    }
    if !OUTLINES.contains(&o.outline.as_str()) {
        return Err(refuse("outline", &format!("unknown outline {}", o.outline)));
    }
    for (name, v) in [("glassT", o.glass_t), ("matT", o.mat_t), ("backT", o.back_t), ("lip", o.lip), ("clear", o.clear)] {
        if !(v.is_finite() && v >= 0.0) {
            return Err(refuse("rabbet", &format!("the {name} must be zero or more")));
        }
    }
    if !(o.lip >= 1.0) {
        return Err(refuse("rabbet", "the lip must be at least 1 mm"));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub pts: Vec<P2>,
    pub depth: f64,
    pub sr: f64,
    pub z0: f64,
    pub flattened: bool,
    pub overhang: f64,
    pub bridge: f64,
}

/// The closed section in (s, z) turned counter-clockwise, ready to be swept.
pub fn section_of(o: &FrameOpts) -> Res<Section> {
    section_with(o, &Extra::default())
}
/// `sectionOf(o)` with the 0.15 to 0.17 options.
pub fn section_with(o: &FrameOpts, x: &Extra) -> Res<Section> {
    check(o, x)?;
    let (lip, clear, w, h, max_o) = (o.lip, o.clear, o.mould_w, o.mould_h, o.max_overhang.min(85.0).max(5.0));
    let depth = o.glass_t + o.mat_t + o.back_t + if x.deep || with_buttons(o, x) { BUTTON.t } else { 1.0 };
    let sr = lip + clear;
    let z0 = depth + LIP_T;
    if !(w >= sr + 3.0) {
        return Err(refuse("rabbet", "the moulding is too narrow"));
    }
    if !(h >= z0 + 0.6) {
        return Err(refuse("rabbet", "the moulding is too low for the glass, mat and backing"));
    }
    let mut front: Vec<P2> = profile_unit(&o.profile)?.iter().map(|[x, y]| [x * w, z0 + y * (h - z0)]).collect();
    let mut flattened = false;
    let tan_m = (max_o * core::f64::consts::PI / 180.0).tan();
    let mut fixed: Vec<P2> = Vec::new();
    if let Some(p0) = front.first().copied() {
        fixed.push(p0);
    }
    for i in 1..front.len() {
        let prev = front[i - 1];
        let cur = front[i];
        let mut ds = cur[0] - prev[0];
        let dz = cur[1] - prev[1];
        if ds < -1e-9 {
            let ang = (-ds).atan2(dz.abs());
            if ang > (max_o * core::f64::consts::PI / 180.0) + 1e-9 {
                let nd = dz.abs() * tan_m;
                ds = -nd;
                flattened = true;
            }
        }
        let x = fixed.last().map_or(0.0, |q| q[0]) + ds;
        fixed.push([x, cur[1]]);
    }
    front = fixed;
    let end = front.last().map_or(w, |p| p[0]);
    if flattened && (end - w).abs() > 1e-9 {
        let k = w / end;
        front = front.iter().map(|[s, z]| [s * k, *z]).collect();
    }
    let z_end = front.last().map_or(z0, |p| p[1]);
    let head: Vec<P2>;
    let c = if o.edge == "square" { 0.0 } else { x.edge_size.unwrap_or(2.5).min(w * 0.3).min((z_end - 0.4) * 0.6) };
    if o.edge != "square" && c >= 0.3 {
        let v = [w, z_end];
        let q = [w, z_end - c];
        let cut_c = trim_end(&front, c);
        let p = cut_c.last().copied().unwrap_or(v);
        let mut hd = if o.edge == "bead" {
            let ga = trim_end(&front, c * 2.0);
            let gb = trim_end(&front, c * 1.2);
            let a = ga.last().copied().unwrap_or(p);
            let bp = gb.last().copied().unwrap_or(p);
            let mut vv = ga;
            vv.push([(a[0] + bp[0]) / 2.0, (a[1] + bp[1]) / 2.0 - c * 0.45]);
            vv.push(bp);
            vv.push(p);
            vv
        } else {
            cut_c
        };
        if o.edge == "chamfer" {
            hd.push(q);
        } else if o.edge == "round" || o.edge == "bead" {
            for i in 1..=8 {
                let t = i as f64 / 8.0;
                let x = (1.0 - t) * (1.0 - t) * p[0] + 2.0 * t * (1.0 - t) * v[0] + t * t * q[0];
                let y = (1.0 - t) * (1.0 - t) * p[1] + 2.0 * t * (1.0 - t) * v[1] + t * t * q[1];
                hd.push([x, y]);
            }
        } else {
            let zz = p[1] - c * 0.5;
            hd.push([p[0], zz]);
            hd.push([w, zz]);
        }
        head = hd;
    } else {
        head = front;
    }
    let mut raw: Vec<P2> = vec![[sr, 0.0], [w, 0.0]];
    raw.extend(head.iter().rev().copied());
    raw.push([0.0, depth]);
    raw.push([sr, depth]);
    let mut pts: Vec<P2> = Vec::new();
    for i in 0..raw.len() {
        let p = raw[i];
        let q = raw[(i + raw.len() - 1) % raw.len()];
        if (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-7 {
            pts.push(p);
        }
    }
    if !simple_polygon(&pts) {
        return Err(refuse("profile", "this profile and edge cross themselves at this size"));
    }
    let mut overhang = 0.0f64;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let (ds, dz) = (b[0] - a[0], b[1] - a[1]);
        let flat_at = |z: f64| (a[1] - z).abs() < 1e-9 && (b[1] - z).abs() < 1e-9;
        if ds > 1e-9 && !flat_at(0.0) && !flat_at(depth) {
            overhang = overhang.max(ds.atan2(dz.abs()) * 180.0 / core::f64::consts::PI);
        }
    }
    Ok(Section { pts, depth, sr, z0, flattened, overhang, bridge: sr })
}

#[derive(Clone, Debug)]
pub struct Geom {
    pub kind: &'static str,
    pub a: f64,
    pub b: f64,
    pub r: f64,
    pub yc: f64,
}

pub fn geom(o: &FrameOpts) -> Res<Geom> {
    let a = o.pic_w / 2.0;
    let b = o.pic_h / 2.0;
    let lip = o.lip;
    match o.outline.as_str() {
        "rect" => {
            if !(a - lip >= 1.0 && b - lip >= 1.0) {
                return Err(refuse("size", "the lip is wider than the picture allows"));
            }
            Ok(Geom { kind: "rect", a, b, r: 0.0, yc: 0.0 })
        }
        "rounded" => {
            let r = o.corner_r;
            if !(r > lip + 0.3) {
                return Err(refuse("radius", "the corner radius must be more than the lip"));
            }
            if !(r <= a.min(b) - 0.1) {
                return Err(refuse("radius", "the corner radius is too big for the picture"));
            }
            Ok(Geom { kind: "rounded", a, b, r, yc: 0.0 })
        }
        "arch" => {
            if !(o.pic_h - a >= 2.0) {
                return Err(refuse("size", "an arch must be at least half as high as it is wide plus 2 mm"));
            }
            if !(a - lip > 0.3) {
                return Err(refuse("radius", "the lip is wider than the arch allows"));
            }
            Ok(Geom { kind: "arch", a, b, r: 0.0, yc: b - a })
        }
        _ => {
            let rmin = if a >= b { b * b / a } else { a * a / b };
            if !(rmin - lip > 0.3) {
                return Err(refuse("radius", "the oval turns too tightly for this lip"));
            }
            Ok(Geom { kind: "oval", a, b, r: 0.0, yc: 0.0 })
        }
    }
}

/// Points of the outline offset by t (negative inside the picture's edge); the same count for every t.
pub fn ring_at(g: &Geom, t: f64, n: usize) -> Vec<P2> {
    let (a, b) = (g.a, g.b);
    let mut p: Vec<P2> = Vec::new();
    if g.kind == "rect" {
        return vec![[a + t, -(b + t)], [a + t, b + t], [-(a + t), b + t], [-(a + t), -(b + t)]];
    }
    if g.kind == "rounded" {
        let r = g.r + t;
        let cx = a - g.r;
        let cy = b - g.r;
        let mut corner = |sx: f64, sy: f64, a0: f64| {
            for i in 0..=n {
                let ph = ((a0 + 90.0 * i as f64 / n as f64) * core::f64::consts::PI) / 180.0;
                p.push([sx * cx + r * ph.cos(), sy * cy + r * ph.sin()]);
            }
        };
        corner(1.0, -1.0, -90.0);
        corner(1.0, 1.0, 0.0);
        corner(-1.0, 1.0, 90.0);
        corner(-1.0, -1.0, 180.0);
        return p;
    }
    if g.kind == "arch" {
        let r = a + t;
        let m = 8usize.max(n * 3);
        p.push([r, -(b + t)]);
        for i in 0..=m {
            let ph = core::f64::consts::PI * i as f64 / m as f64;
            p.push([r * ph.cos(), g.yc + r * ph.sin()]);
        }
        p.push([-r, -(b + t)]);
        return p;
    }
    let m = 24usize.max(n * 8);
    for j in 0..m {
        let th = TAU * j as f64 / m as f64;
        let (c, s) = (th.cos(), th.sin());
        let l = (b * c).hypot(a * s);
        p.push([a * c + (t * b * c) / l, b * s + (t * a * s) / l]);
    }
    p
}

struct Builder {
    v: Vec<[f64; 3]>,
    tris: Vec<[usize; 3]>,
}
impl Builder {
    fn new() -> Builder {
        Builder { v: Vec::new(), tris: Vec::new() }
    }
    fn add(&mut self, pts: &[P2], z: f64) -> Vec<usize> {
        pts.iter()
            .map(|p| {
                self.v.push([p[0], p[1], z]);
                self.v.len() - 1
            })
            .collect()
    }
    fn t(&mut self, a: usize, b: usize, c: usize) {
        if a != b && b != c && a != c {
            self.tris.push([a, b, c]);
        }
    }
    fn strip(&mut self, a: &[usize], b: &[usize]) {
        let n = a.len();
        for j in 0..n {
            let j1 = (j + 1) % n;
            if let (Some(&a0), Some(&a1), Some(&b0), Some(&b1)) = (a.get(j), a.get(j1), b.get(j1), b.get(j)) {
                self.t(a0, a1, b0);
                self.t(a0, b0, b1);
            }
        }
    }
    fn out(&self) -> Vec<Tri> {
        let mut r: Vec<Tri> =
            self.tris.iter().filter_map(|[a, b, c]| Some([*self.v.get(*a)?, *self.v.get(*b)?, *self.v.get(*c)?])).collect();
        if volume(&r) < 0.0 {
            r = r.into_iter().map(|[a, b, c]| [a, c, b]).collect();
        }
        r
    }
}
pub fn volume(tris: &[Tri]) -> f64 {
    let mut v = 0.0;
    for [a, b, c] in tris {
        v += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
    }
    v
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameStats {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub triangles: usize,
    pub volume: f64,
    pub flattened: bool,
    pub overhang: f64,
    pub bridge: f64,
    pub rabbet_depth: f64,
    pub rabbet_w: f64,
    pub rabbet_h: f64,
    pub window_w: f64,
    pub window_h: f64,
    pub back_w: f64,
    pub mesh: bool,
    /// 0.17: the turn buttons made, how many found no room, and whether the back was too narrow for any
    pub buttons: usize,
    pub buttons_left: usize,
    pub buttons_narrow: bool,
}
#[derive(Clone, Debug)]
pub struct FrameRings {
    pub geom: Geom,
    pub sec: Section,
    pub outer: Vec<P2>,
    pub opts: FrameOpts,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TabSpot {
    pub x: f64,
    pub y: f64,
    pub nx: f64,
    pub ny: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct HangSpot {
    pub x: f64,
    pub y: f64,
    pub dia: f64,
    pub slot: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameSpots {
    pub tabs: Vec<TabSpot>,
    pub hang: Option<HangSpot>,
    /// 0.16: every keyhole (one, or two with `hangers: two`)
    pub hangs: Vec<HangSpot>,
    /// 0.17: the turn buttons' pins and outward normals
    pub buttons: Vec<TabSpot>,
}
#[derive(Clone, Debug)]
pub struct Frame {
    pub tris: Vec<Tri>,
    pub stats: FrameStats,
    pub rings: FrameRings,
    pub spots: FrameSpots,
}

/// `frameSolid(o)`: one closed skin without the tabs or the hanging slot.
pub fn frame_solid(o: &FrameOpts) -> Res<Frame> {
    frame_solid_ops(o, None)
}

/// `frameSolid(o)` with the join/cut booleans: the turn tabs and the keyhole hanging slot are cut from the skin.
pub fn frame_solid_ops(o: &FrameOpts, ops: Option<&mut dyn BoolOps>) -> Res<Frame> {
    frame_solid_with(o, &Extra::default(), ops)
}

/// `frameSolid(o)` of 0.17: the options of `FrameOpts` and `Extra` (hangers one or two, turn buttons with their play, a deeper rabbet).
pub fn frame_solid_with(o: &FrameOpts, x: &Extra, mut ops: Option<&mut dyn BoolOps>) -> Res<Frame> {
    let sec = section_with(o, x)?;
    let g = geom(o)?;
    let n = o.n;
    let mut b = Builder::new();
    let mut ids: Vec<Vec<usize>> = Vec::new();
    for [s, z] in &sec.pts {
        ids.push(b.add(&ring_at(&g, *s - o.lip, n), *z));
    }
    for k in 0..ids.len() {
        let a = ids.get(k).cloned().unwrap_or_default();
        let c = ids.get((k + 1) % ids.len()).cloned().unwrap_or_default();
        b.strip(&a, &c);
    }
    let mut tris = b.out();
    let mut spots = FrameSpots::default();
    let back_w0 = o.mould_w - sec.sr;
    // turn tabs: a recess at the back beside the rabbet wall
    let buttons_on = with_buttons(o, x);
    let play = x.play.unwrap_or(0.3);
    if buttons_on {
        if !(play >= BUTTON.play_min - 1e-9 && play <= BUTTON.play_max + 1e-9) {
            return Err(refuse("play", "the play round the pin must be 0.1 to 0.5 mm"));
        }
        if ops.is_none() {
            return Err(refuse("cut", "the turn buttons need the solid library"));
        }
    }
    if o.tabs > 0.0 && !buttons_on {
        let Some(ops) = ops.as_deref_mut() else { return Err(refuse("cut", "the tabs need the solid library")) };
        let l = 8.0f64.min(back_w0 - 3.0);
        let wtab = 14.0;
        let dcap = 2.0f64.min(sec.z0 - 1.0);
        if !(l >= 3.0 && dcap >= 0.8) {
            return Err(refuse("tabs", "the back is too narrow for turn tabs"));
        }
        let t = sec.sr + 1.0 + l / 2.0 - o.lip;
        let cnt = (js::round(o.tabs) as i64).max(1);
        let mut list = tab_spots(&g, o, t, js::round(o.tabs) as i64, wtab)?;
        for (i, sp) in list.iter_mut().enumerate() {
            let off = 0.12 * (i as i64 % cnt) as f64;
            sp.x += sp.nx * off;
            sp.y += sp.ny * off;
        }
        spots.tabs = list.clone();
        for sp in &list {
            let ex = [-sp.ny, sp.nx];
            let c = [sp.x, sp.y];
            let poly: Vec<P2> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
                .iter()
                .map(|[i, j]| [c[0] + sp.nx * j * l / 2.0 + ex[0] * i * wtab / 2.0, c[1] + sp.ny * j * l / 2.0 + ex[1] * i * wtab / 2.0])
                .collect();
            let r = ops.cut(&tris, &prism(&poly, -1.0, dcap))?;
            tris = r;
        }
    }
    // hangers in the back of the top bar: one keyhole in the middle, or two (0.16 MW.1018; `hang: true` is the older way to ask for one)
    let hangers = x.hangers.clone().unwrap_or_else(|| if o.hang { "middle".into() } else { "none".into() });
    if !HANGERS.contains(&hangers.as_str()) {
        return Err(refuse("hang", "unknown hangers choice"));
    }
    if hangers != "none" {
        let two = hangers == "two";
        if two && g.kind != "rect" && g.kind != "rounded" {
            return Err(refuse("hang", "two keyholes need a straight top bar"));
        }
        let Some(ops) = ops.as_deref_mut() else { return Err(refuse("cut", "the hanging slot needs the solid library")) };
        let hd = 8.0f64.min(back_w0 - 4.0);
        let slot = back_w0 - hd - 2.5;
        let dcap = 3.0f64.min(sec.z0 - 1.0);
        if !(hd >= 4.0 && slot >= 3.0 && dcap >= 0.8) {
            return Err(refuse("hang", "the back is too narrow for a keyhole slot"));
        }
        let y_at = |s: f64| -> f64 {
            let t = s - o.lip;
            if g.kind == "arch" { g.yc + g.a + t } else { g.b + t }
        };
        let y_head = y_at(sec.sr + 1.0 + hd / 2.0);
        let y_top = y_head + slot;
        let mut xs = vec![0.0];
        if two {
            // a quarter of the outer width from the middle, kept 6 mm clear of the inside corners (and so away from a split frame's cuts)
            let straight = if g.kind == "rounded" { g.a - g.r } else { g.a };
            let xx = ((g.a + o.mould_w - o.lip) / 2.0).min(straight - 6.0 - hd / 2.0);
            if !(xx >= hd / 2.0 + 3.0) {
                return Err(refuse("hang", "the top bar is too short for two keyholes"));
            }
            xs = vec![-xx, xx];
        }
        for &xv in &xs {
            let head = cylinder([xv, y_head, -1.0], [xv, y_head, dcap], hd / 2.0, 24);
            let bar =
                prism(&[[xv - hd * 0.25, y_head], [xv + hd * 0.25, y_head], [xv + hd * 0.25, y_top], [xv - hd * 0.25, y_top]], -1.0, dcap);
            let c1 = ops.cut(&tris, &head)?;
            tris = ops.cut(&c1, &bar)?;
        }
        spots.hangs = xs.iter().map(|&xv| HangSpot { x: xv, y: y_head, dia: hd, slot }).collect();
        if !two {
            spots.hang = spots.hangs.first().cloned();
        }
    }
    // turn buttons, after the hangers so that they keep clear of the keyholes
    let (mut buttons, mut buttons_left) = (0usize, 0usize);
    if buttons_on {
        let Some(ops) = ops.as_deref_mut() else { return Err(refuse("cut", "the turn buttons need the solid library")) };
        let list = button_spots(&g, o, x.split, &sec, play, &spots.hangs, None);
        buttons = list.spots.len();
        buttons_left = list.left;
        spots.buttons = list.spots.clone();
        for bt in &list.spots {
            let m = button_solids(bt, play, ops)?;
            let cut = ops.cut(&tris, &m.pocket)?;
            let mut joined = ops.join(&[cut, m.pin, m.head])?;
            joined.extend(m.bar);
            tris = joined;
        }
    } else if x.buttons && o.tabs > 0.0 {
        buttons_left = (if g.kind == "arch" { 3 } else { 4 }) * js::round(o.tabs) as usize;
    }
    if tris.len() > MAX_TRIS {
        return Err(refuse("size", "this makes more triangles than allowed"));
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for t in &tris {
        for p in t {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let back_w = o.mould_w - sec.sr;
    let stats = FrameStats {
        width: hi[0] - lo[0],
        depth: hi[1] - lo[1],
        height: hi[2] - lo[2],
        triangles: tris.len(),
        volume: volume(&tris) / 1000.0,
        flattened: sec.flattened,
        overhang: sec.overhang,
        bridge: sec.bridge,
        rabbet_depth: sec.depth,
        rabbet_w: o.pic_w + 2.0 * o.clear,
        rabbet_h: o.pic_h + 2.0 * o.clear,
        window_w: o.pic_w - 2.0 * o.lip,
        window_h: o.pic_h - 2.0 * o.lip,
        back_w,
        mesh: tris.len() > GROUP_MAX_TRIS,
        buttons,
        buttons_left,
        buttons_narrow: x.buttons && o.tabs > 0.0 && !buttons_on,
    };
    let outer = ring_at(&g, o.mould_w - o.lip, n);
    Ok(Frame { tris, stats, rings: FrameRings { geom: g, sec, outer, opts: o.clone() }, spots })
}

/// A prism on a convex plan polygon from z0 to z1 (a fan on each cap): a cutter.
pub fn prism(poly: &[P2], z0: f64, z1: f64) -> Vec<Tri> {
    let mut b = Builder::new();
    let lo = b.add(poly, z0);
    let hi = b.add(poly, z1);
    b.strip(&lo, &hi);
    let n = poly.len() as f64;
    let cx = poly.iter().map(|p| p[0]).sum::<f64>() / n;
    let cy = poly.iter().map(|p| p[1]).sum::<f64>() / n;
    let cl = b.v.len();
    b.v.push([cx, cy, z0]);
    let ch = b.v.len();
    b.v.push([cx, cy, z1]);
    let nlen = poly.len();
    for j in 0..nlen {
        let j1 = (j + 1) % nlen;
        if let (Some(&l0), Some(&l1), Some(&h0), Some(&h1)) = (lo.get(j), lo.get(j1), hi.get(j), hi.get(j1)) {
            b.t(cl, l1, l0);
            b.t(ch, h0, h1);
        }
    }
    b.out()
}

/// A cylinder from p0 to p1 (3D points), radius r (a cutter).
pub fn cylinder(p0: [f64; 3], p1: [f64; 3], r: f64, seg: usize) -> Vec<Tri> {
    let ax = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let l = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
    let d = [ax[0] / l, ax[1] / l, ax[2] / l];
    let h = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let mut u = [d[1] * h[2] - d[2] * h[1], d[2] * h[0] - d[0] * h[2], d[0] * h[1] - d[1] * h[0]];
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    u = [u[0] / ul, u[1] / ul, u[2] / ul];
    let w = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]];
    let mut b = Builder::new();
    let ring = |b: &mut Builder, p: [f64; 3]| -> Vec<usize> {
        (0..seg)
            .map(|j| {
                let a = TAU * j as f64 / seg as f64;
                b.v.push([
                    p[0] + r * (a.cos() * u[0] + a.sin() * w[0]),
                    p[1] + r * (a.cos() * u[1] + a.sin() * w[1]),
                    p[2] + r * (a.cos() * u[2] + a.sin() * w[2]),
                ]);
                b.v.len() - 1
            })
            .collect()
    };
    let aa = ring(&mut b, p0);
    let bb = ring(&mut b, p1);
    let ca = b.v.len();
    b.v.push(p0);
    let cb = b.v.len();
    b.v.push(p1);
    for j in 0..seg {
        let j1 = (j + 1) % seg;
        if let (Some(&a0), Some(&a1), Some(&b0), Some(&b1)) = (aa.get(j), aa.get(j1), bb.get(j), bb.get(j1)) {
            b.t(a0, a1, b1);
            b.t(a0, b1, b0);
            b.t(ca, a1, a0);
            b.t(cb, b0, b1);
        }
    }
    b.out()
}

/// Where turn-tab recesses go at ring offset t: the recesses with the outward normal.
pub fn tab_spots(g: &Geom, o: &FrameOpts, t: f64, cnt: i64, wtab: f64) -> Res<Vec<TabSpot>> {
    let mut out: Vec<TabSpot> = Vec::new();
    let mut line = |len: f64, mk: &dyn Fn(f64) -> TabSpot| -> Res<()> {
        let u = len - wtab / 2.0 - 3.0;
        if !(u > 0.0) {
            return Err(refuse("tabs", "a side is too short for turn tabs"));
        }
        for i in 0..cnt {
            let p = if cnt == 1 { 0.0 } else { -u + (2.0 * u * i as f64) / (cnt - 1) as f64 };
            out.push(mk(p));
        }
        Ok(())
    };
    let (a, b) = (g.a, g.b);
    if g.kind == "rect" || g.kind == "rounded" {
        let sx = if g.kind == "rounded" { g.a - g.r } else { g.a + t };
        let sy = if g.kind == "rounded" { g.b - g.r } else { g.b + t };
        line(sx, &|u| TabSpot { x: u, y: -(b + t), nx: 0.0, ny: -1.0 })?;
        line(sy, &|u| TabSpot { x: a + t, y: u, nx: 1.0, ny: 0.0 })?;
        line(sx, &|u| TabSpot { x: u, y: b + t, nx: 0.0, ny: 1.0 })?;
        line(sy, &|u| TabSpot { x: -(a + t), y: u, nx: -1.0, ny: 0.0 })?;
    } else if g.kind == "arch" {
        let half = (g.yc + b + t) / 2.0;
        let mid = (g.yc - (b + t)) / 2.0;
        line(a + t, &|u| TabSpot { x: u, y: -(b + t), nx: 0.0, ny: -1.0 })?;
        line(half, &|u| TabSpot { x: a + t, y: mid + u, nx: 1.0, ny: 0.0 })?;
        line(half, &|u| TabSpot { x: -(a + t), y: mid + u, nx: -1.0, ny: 0.0 })?;
    } else {
        let m = cnt * 4;
        for j in 0..m {
            let th = TAU * (j as f64 + 0.5) / m as f64;
            let (c, s) = (th.cos(), th.sin());
            let l = (b * c).hypot(a * s);
            out.push(TabSpot { x: a * c + (t * b * c) / l, y: b * s + (t * a * s) / l, nx: (b * c) / l, ny: (a * s) / l });
        }
    }
    let _ = o;
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SplitStats {
    pub triangles: usize,
    pub volume: f64,
}
#[derive(Clone, Debug)]
pub struct SplitPiece {
    pub tris: Vec<Tri>,
    pub index: usize,
    pub dx: f64,
    pub dy: f64,
    pub stats: SplitStats,
}

fn clip_half(poly: &[P2], h: [f64; 3]) -> Vec<P2> {
    let [nx, ny, c] = h;
    let mut out: Vec<P2> = Vec::new();
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let dp = nx * p[0] + ny * p[1] - c;
        let dq = nx * q[0] + ny * q[1] - c;
        if dp <= 0.0 {
            out.push(p);
        }
        if (dp < 0.0 && dq > 0.0) || (dp > 0.0 && dq < 0.0) {
            let t = dp / (dp - dq);
            out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
    out
}

struct Ray {
    o: P2,
    u: P2,
}
/// The four cuts (counter-clockwise from the upper right) and the extra half-planes of each piece.
fn split_cuts(g: &Geom) -> (Vec<Ray>, Vec<Vec<[f64; 3]>>) {
    let r2 = core::f64::consts::FRAC_1_SQRT_2;
    let ray = |o: P2, u: P2| Ray { o, u };
    if g.kind == "rect" || g.kind == "rounded" {
        let cx = if g.kind == "rounded" { g.a - g.r } else { g.a };
        let cy = if g.kind == "rounded" { g.b - g.r } else { g.b };
        (
            vec![ray([cx, cy], [r2, r2]), ray([-cx, cy], [-r2, r2]), ray([-cx, -cy], [-r2, -r2]), ray([cx, -cy], [r2, -r2])],
            vec![vec![], vec![], vec![], vec![]],
        )
    } else if g.kind == "arch" {
        (
            vec![ray([0.0, g.yc], [r2, r2]), ray([0.0, g.yc], [-r2, r2]), ray([-g.a, -g.b], [-r2, -r2]), ray([g.a, -g.b], [r2, -r2])],
            vec![vec![], vec![[1.0, 0.0, 0.0]], vec![], vec![[-1.0, 0.0, 0.0]]],
        )
    } else {
        let l = g.a.hypot(g.b);
        let (ca, sa) = (g.a / l, g.b / l);
        (
            vec![ray([0.0, 0.0], [ca, sa]), ray([0.0, 0.0], [-ca, sa]), ray([0.0, 0.0], [-ca, -sa]), ray([0.0, 0.0], [ca, -sa])],
            vec![vec![], vec![], vec![], vec![]],
        )
    }
}

fn ray_hit(ray: &Ray, ring: &[P2]) -> Option<P2> {
    for i in 0..ring.len() {
        let p = ring[i];
        let q = ring[(i + 1) % ring.len()];
        let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
        let den = ray.u[0] * ey - ray.u[1] * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let tt = ((p[0] - ray.o[0]) * ey - (p[1] - ray.o[1]) * ex) / den;
        let uu = ((p[0] - ray.o[0]) * ray.u[1] - (p[1] - ray.o[1]) * ray.u[0]) / den;
        if tt > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&uu) {
            return Some([ray.o[0] + ray.u[0] * tt, ray.o[1] + ray.u[1] * tt]);
        }
    }
    None
}

/// `splitFrame(f, o)`: four pieces cut at the miters with a pair of pegs and sockets at each joint, laid apart by gap.
pub fn split_frame(frame: &Frame, ops: &mut dyn BoolOps, gap: Option<f64>) -> Res<Vec<SplitPiece>> {
    let g = &frame.rings.geom;
    let o = &frame.rings.opts;
    let sec = &frame.rings.sec;
    let (rays, extra) = split_cuts(g);
    let big = o.pic_w.max(o.pic_h) * 3.0 + 200.0;
    let z_top = o.mould_h + 1.0;
    let key_r = 3.0f64.min(((sec.z0 - 0.5) * 0.28).max(1.2));
    let gap_k = 0.25;
    let back_w = o.mould_w - sec.sr;
    if !(back_w >= 2.0 * key_r + 2.0) {
        return Err(refuse("split", "the moulding is too narrow for keys"));
    }
    let s_key: Vec<f64> =
        if back_w >= 4.0 * key_r + 6.0 { vec![sec.sr + back_w * 0.3, sec.sr + back_w * 0.7] } else { vec![sec.sr + back_w / 2.0] };
    let key_len = (0.4 * back_w).max(3.0).min(8.0);
    let mut key_pos: Vec<Vec<P2>> = Vec::new();
    for k in 0..4 {
        let mut ps: Vec<P2> = Vec::new();
        for s in &s_key {
            let ring = ring_at(g, *s - o.lip, 40);
            match rays.get(k).and_then(|r| ray_hit(r, &ring)) {
                Some(p) => ps.push(p),
                None => return Err(refuse("split", "a cut misses the frame")),
            }
        }
        key_pos.push(ps);
    }
    let mut pieces: Vec<Vec<Tri>> = Vec::new();
    for j in 0..4 {
        let a = rays.get(j).ok_or_else(|| refuse("split", "missing cut"))?;
        let b = rays.get((j + 1) % 4).ok_or_else(|| refuse("split", "missing cut"))?;
        let ha = [a.u[1], -a.u[0], a.u[1] * a.o[0] - a.u[0] * a.o[1]];
        let hb = [-b.u[1], b.u[0], -b.u[1] * b.o[0] + b.u[0] * b.o[1]];
        let mut hs: Vec<[f64; 3]> = vec![ha, hb];
        if let Some(e) = extra.get(j) {
            hs.extend(e.iter().copied());
        }
        let mut kept: Vec<P2> = vec![[-big, -big], [big, -big], [big, big], [-big, big]];
        for h in &hs {
            kept = clip_half(&kept, *h);
        }
        if kept.len() < 3 {
            return Err(refuse("split", "the cuts leave no piece"));
        }
        let mut tr = frame.tris.clone();
        for h in &hs {
            let away = clip_half(&[[-big, -big], [big, -big], [big, big], [-big, big]], [-h[0], -h[1], -h[2]]);
            if away.len() >= 3 {
                tr = ops.cut(&tr, &prism(&away, -2.0, z_top + 1.0))?;
            }
        }
        pieces.push(tr);
    }
    let mut adds: Vec<Vec<Vec<Tri>>> = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut subs: Vec<Vec<Vec<Tri>>> = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let zc = (sec.z0 - 0.4).min(6.0) / 2.0 + 0.2;
    for k in 0..4 {
        let Some(r) = rays.get(k) else { continue };
        let nrm = [-r.u[1], r.u[0]];
        if let Some(ps) = key_pos.get(k) {
            for p in ps {
                let add = cylinder(
                    [p[0] - nrm[0] * 1.5, p[1] - nrm[1] * 1.5, zc],
                    [p[0] + nrm[0] * key_len, p[1] + nrm[1] * key_len, zc],
                    key_r,
                    16,
                );
                if let Some(a) = adds.get_mut((k + 3) % 4) {
                    a.push(add);
                }
                let sub = cylinder(
                    [p[0] - nrm[0] * 0.01, p[1] - nrm[1] * 0.01, zc],
                    [p[0] + nrm[0] * (key_len + 0.5), p[1] + nrm[1] * (key_len + 0.5), zc],
                    key_r + gap_k,
                    16,
                );
                if let Some(s) = subs.get_mut(k) {
                    s.push(sub);
                }
            }
        }
    }
    let gap = gap.unwrap_or(15.0);
    let mut out: Vec<SplitPiece> = Vec::new();
    for j in 0..4 {
        let mut tr = pieces.get(j).cloned().unwrap_or_default();
        for s in subs.get(j).cloned().unwrap_or_default() {
            tr = ops.cut(&tr, &s)?;
        }
        if let Some(a) = adds.get(j)
            && !a.is_empty()
        {
            let mut all = vec![tr];
            all.extend(a.iter().cloned());
            tr = ops.join(&all)?;
        }
        let mut ex_lo = [f64::INFINITY; 3];
        let mut ex_hi = [f64::NEG_INFINITY; 3];
        for t in &tr {
            for p in t {
                for k in 0..3 {
                    ex_lo[k] = ex_lo[k].min(p[k]);
                    ex_hi[k] = ex_hi[k].max(p[k]);
                }
            }
        }
        let c = [(ex_lo[0] + ex_hi[0]) / 2.0, (ex_lo[1] + ex_hi[1]) / 2.0];
        let l = c[0].hypot(c[1]);
        let l = if l == 0.0 { 1.0 } else { l };
        out.push(SplitPiece {
            stats: SplitStats { triangles: tr.len(), volume: volume(&tr) / 1000.0 },
            tris: tr,
            index: j,
            dx: c[0] / l * gap,
            dy: c[1] / l * gap,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paper_sizes() {
        assert_eq!(paper_size("A4"), Some([210.0, 297.0]));
        assert_eq!(paper_size("8x10"), Some([203.2, 254.0]));
        assert_eq!(paper_size("nope"), None);
    }
}

/* ---------- turn buttons (0.17) ---------- */

/// `roundHull(centers, r, outside)`: the convex outline of circles of radius r round the given centres, counter-clockwise; `outside` keeps the
/// polygon outside the circles.
fn round_hull(centers: &[P2], r: f64, outside: bool) -> Vec<P2> {
    let n = 32usize;
    let big = if outside { r / (core::f64::consts::PI / n as f64).cos() } else { r };
    let mut p: Vec<P2> = Vec::new();
    for [x, y] in centers {
        for i in 0..n {
            let a = (TAU * i as f64) / n as f64;
            p.push([x + big * a.cos(), y + big * a.sin()]);
        }
    }
    p.sort_by(|a, b| {
        a[0].partial_cmp(&b[0]).unwrap_or(core::cmp::Ordering::Equal).then(a[1].partial_cmp(&b[1]).unwrap_or(core::cmp::Ordering::Equal))
    });
    let turn = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |list: &[P2]| -> Vec<P2> {
        let mut h: Vec<P2> = Vec::new();
        for &q in list {
            while h.len() > 1 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 1e-9 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let rev: Vec<P2> = p.iter().rev().copied().collect();
    let mut out = half(&p);
    out.extend(half(&rev));
    out
}
/// From the pin to the centre of the far round end.
const REACH: f64 = BUTTON.len - BUTTON.w;

/// A button's own frame: u along the frame side, v toward the window; the pin at (0, 0).
fn place_in(b: &TabSpot, poly: &[P2]) -> Vec<P2> {
    poly.iter().map(|[u, v]| [b.x - b.ny * u - b.nx * v, b.y + b.nx * u - b.ny * v]).collect()
}

/// `pocketOutline(b, play)`: everything the bar passes over on its quarter turn, plus the play.
pub fn pocket_outline(b: &TabSpot, play: f64) -> Vec<P2> {
    let mut c: Vec<P2> = vec![[0.0, 0.0]];
    for i in 0..=12 {
        let a = (core::f64::consts::PI / 2.0) * (i as f64 / 12.0);
        c.push([REACH * a.cos(), REACH * a.sin()]);
    }
    place_in(b, &round_hull(&c, BUTTON.w / 2.0 + play, true))
}

/// `barOutline(b, turned)`: the bar's outline, drawn along the frame (turned = false) or a quarter turned over the backing (turned = true).
pub fn bar_outline(b: &TabSpot, turned: bool) -> Vec<P2> {
    place_in(b, &round_hull(&[[0.0, 0.0], if turned { [0.0, REACH] } else { [REACH, 0.0] }], BUTTON.w / 2.0, false))
}

/// `{pocket (cutter), pin, head (joined to the frame), bar (its own shell)}` for one button.
#[derive(Clone, Debug)]
pub struct ButtonSolids {
    pub pocket: Vec<Tri>,
    pub pin: Vec<Tri>,
    pub head: Vec<Tri>,
    pub bar: Vec<Tri>,
}
/// `buttonSolids(b, play, cut)`.
pub fn button_solids(b: &TabSpot, play: f64, ops: &mut dyn BoolOps) -> Res<ButtonSolids> {
    let (pin_r, head_t, head_over, t) = (BUTTON.pin_r, BUTTON.head_t, BUTTON.head_over, BUTTON.t);
    let floor = t + play;
    let seg = 32usize;
    let out = 1.0 / (core::f64::consts::PI / seg as f64).cos();
    let head_r = pin_r + play + head_over;
    let cyl = |r: f64, z0: f64, z1: f64| cylinder([b.x, b.y, z0], [b.x, b.y, z1], r, seg);
    let mut bar = prism(&bar_outline(b, false), 0.0, t);
    bar = ops.cut(&bar, &cyl((pin_r + play) * out, -1.0, t + 1.0))?;
    bar = ops.cut(&bar, &cyl((head_r + play) * out, -1.0, head_t + play))?;
    Ok(ButtonSolids {
        pocket: prism(&pocket_outline(b, play), -1.0, floor),
        pin: cyl(pin_r, head_t - 0.2, floor + 0.3),
        head: cyl(head_r, 0.0, head_t),
        bar,
    })
}

/// `tooNear(A, B, gap)`: do two convex polygons come closer than `gap`? (separating axes of both)
pub fn too_near(a: &[P2], b: &[P2], gap: f64) -> bool {
    for poly in [a, b] {
        for i in 0..poly.len() {
            let p = poly[i];
            let q = poly[(i + 1) % poly.len()];
            let l = (q[0] - p[0]).hypot(q[1] - p[1]);
            if l < 1e-9 {
                continue;
            }
            let (nx, ny) = ((q[1] - p[1]) / l, (p[0] - q[0]) / l);
            let span = |s: &[P2]| {
                s.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |r, p| {
                    let d = p[0] * nx + p[1] * ny;
                    [js::min(r[0], d), js::max(r[1], d)]
                })
            };
            let (sa, sb) = (span(a), span(b));
            if sa[0] - sb[1] >= gap || sb[0] - sa[1] >= gap {
                return false;
            }
        }
    }
    true
}

/// `inPolygon(p, P)`: the even-odd test.
pub fn in_polygon(p: P2, poly: &[P2]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (pi, pj) = (poly[i], poly[j % n.max(1)]);
        if (pi[1] > p[1]) != (pj[1] > p[1]) && p[0] < ((pj[0] - pi[0]) * (p[1] - pi[1])) / (pj[1] - pi[1]) + pi[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// What `buttonSpots` gives: the places (pin and outward normal) and how many found no room.
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonSpots {
    pub spots: Vec<TabSpot>,
    pub left: usize,
}
enum Side {
    /// a straight side: the outward normal, a point on the side's line, and the farthest pocket middle
    Straight { nx: f64, ny: f64, cx: f64, cy: f64, u: f64 },
    /// the oval: a quarter of the way round counts as a side
    Oval { th0: f64, speed: f64, u: f64 },
}
impl Side {
    fn reach(&self) -> f64 {
        match self {
            Side::Straight { u, .. } | Side::Oval { u, .. } => *u,
        }
    }
    fn at(&self, c: f64, mid: f64, g: &Geom, t: f64) -> TabSpot {
        match self {
            Side::Straight { nx, ny, cx, cy, .. } => TabSpot { x: cx - ny * (c - mid), y: cy + nx * (c - mid), nx: *nx, ny: *ny },
            Side::Oval { th0, speed, .. } => {
                let th = th0 + (c - mid) / speed;
                let (cc, s) = (th.cos(), th.sin());
                let l = (g.b * cc).hypot(g.a * s);
                TabSpot { x: g.a * cc + (t * g.b * cc) / l, y: g.b * s + (t * g.a * s) / l, nx: (g.b * cc) / l, ny: (g.a * s) / l }
            }
        }
    }
}

/// `buttonSpots(G, O, sec, play, hangs, plan)`: where the turn buttons go. A button that would break the outer wall, meet another pocket or a keyhole,
/// or (split frames) lie near a cut is moved along its side toward the middle; if no place fits it is left out and counted. `plan`: how many on
/// [bottom, right, top, left]; None = `round(tabs)` on each. `split`: the frame is to be split (`O.split`).
pub fn button_spots(
    g: &Geom,
    o: &FrameOpts,
    split: bool,
    sec: &Section,
    play: f64,
    hangs: &[HangSpot],
    plan: Option<[usize; 4]>,
) -> ButtonSpots {
    let r = BUTTON.w / 2.0 + play;
    let back_w = o.mould_w - sec.sr;
    let cnt = (js::round(o.tabs).max(1.0)) as usize;
    let wall = BUTTON.wall.min(js::max(0.2, back_w - r - 2.0));
    let d = js::min(8.0, back_w - r / (core::f64::consts::PI / 32.0).cos() - 0.05 - wall);
    if !(d >= BUTTON.pin_r + 0.5) {
        return ButtonSpots { spots: Vec::new(), left: (if g.kind == "arch" { 3 } else { 4 }) * cnt };
    }
    let t = sec.sr + d - o.lip;
    let limit = ring_at(g, o.mould_w - o.lip - wall + 0.02, 40);
    let along = REACH + 2.0 * r;
    let mid = REACH / 2.0; // the pocket's middle, measured from the pin
    let mut sides: Vec<Side> = Vec::new();
    let mut straight = |nx: f64, ny: f64, cx: f64, cy: f64, half: f64| sides.push(Side::Straight { nx, ny, cx, cy, u: half - along / 2.0 });
    if g.kind == "rect" || g.kind == "rounded" {
        let rounded = g.kind == "rounded";
        let hx = if rounded { g.a - g.r + d } else { g.a + o.clear };
        let hy = if rounded { g.b - g.r + d } else { g.b + o.clear };
        straight(0.0, -1.0, 0.0, -(g.b + t), hx);
        straight(1.0, 0.0, g.a + t, 0.0, hy);
        straight(0.0, 1.0, 0.0, g.b + t, hx);
        straight(-1.0, 0.0, -(g.a + t), 0.0, hy);
    } else if g.kind == "arch" {
        let lo = -(g.b + t);
        let hy = (g.yc - lo) / 2.0;
        straight(0.0, -1.0, 0.0, lo, g.a + o.clear);
        straight(1.0, 0.0, g.a + t, (g.yc + lo) / 2.0, hy);
        straight(-1.0, 0.0, -(g.a + t), (g.yc + lo) / 2.0, hy);
    } else {
        for th0 in [1.5 * core::f64::consts::PI, 0.0, 0.5 * core::f64::consts::PI, core::f64::consts::PI] {
            let (c, s) = (th0.cos(), th0.sin());
            let speed = (g.a * s).hypot(g.b * c);
            let half = (speed * core::f64::consts::PI) / 4.0;
            sides.push(Side::Oval { th0, speed, u: half - along / 4.0 });
        }
    }
    let planes: Option<Vec<Vec<[f64; 3]>>> = if split {
        let (rays, extra) = split_cuts(g);
        Some(
            (0..4)
                .filter_map(|j| {
                    let a = rays.get(j)?;
                    let b = rays.get((j + 1) % 4)?;
                    let mut hs =
                        vec![[a.u[1], -a.u[0], a.u[1] * a.o[0] - a.u[0] * a.o[1]], [-b.u[1], b.u[0], -b.u[1] * b.o[0] + b.u[0] * b.o[1]]];
                    hs.extend(extra.get(j).into_iter().flatten().copied());
                    Some(hs)
                })
                .collect(),
        )
    } else {
        None
    };
    let clear_cut = js::max(3.0, js::min(8.0, 0.4 * back_w)) + 1.0;
    // a keyhole and its slot: a box up from the head
    let holes: Vec<Vec<P2>> = hangs
        .iter()
        .map(|h| {
            let k = h.dia / 2.0;
            vec![[h.x - k, h.y - k], [h.x + k, h.y - k], [h.x + k, h.y + h.slot + k], [h.x - k, h.y + h.slot + k]]
        })
        .collect();
    let mut taken: Vec<Vec<P2>> = Vec::new();
    let mut spots: Vec<TabSpot> = Vec::new();
    let mut left = 0usize;
    let fits = |b: &TabSpot, taken: &[Vec<P2>]| -> Option<Vec<P2>> {
        let p = pocket_outline(b, play);
        // only the outer wall is checked: what reaches past the window side is over the open rabbet
        if !p.iter().all(|q| in_polygon(*q, &limit)) {
            return None;
        }
        if taken.iter().any(|q| too_near(&p, q, 1.2)) || holes.iter().any(|q| too_near(&p, q, 1.0)) {
            return None;
        }
        if let Some(pl) = &planes
            && !pl.iter().any(|hs| hs.iter().all(|[nx, ny, c]| p.iter().all(|q| nx * q[0] + ny * q[1] - c <= -clear_cut)))
        {
            return None;
        }
        Some(p)
    };
    for (k, side) in sides.iter().enumerate() {
        let per = plan.map_or(cnt, |pl| pl.get(k).copied().unwrap_or(0));
        for i in 0..per {
            let u = side.reach();
            let want = if per == 1 || u <= 0.0 { 0.0 } else { -u + (2.0 * u * i as f64) / (per - 1) as f64 };
            let mut got: Option<TabSpot> = None;
            let max = js::max(0.0, u) * 2.0 + 8.0;
            let mut step = 0.0f64;
            while step <= max && got.is_none() {
                let tries: Vec<f64> = if step == 0.0 {
                    vec![want]
                } else {
                    vec![want + if want > 0.0 { -step } else { step }, want + if want > 0.0 { step } else { -step }]
                };
                for c in tries {
                    if c.abs() > js::max(0.0, u) + 1e-9 {
                        continue;
                    }
                    let b = side.at(c, mid, g, t);
                    if let Some(p) = fits(&b, &taken) {
                        got = Some(b);
                        taken.push(p);
                        break;
                    }
                }
                step += 1.0;
            }
            match got {
                Some(b) => spots.push(b),
                None => left += 1,
            }
        }
    }
    ButtonSpots { spots, left }
}
