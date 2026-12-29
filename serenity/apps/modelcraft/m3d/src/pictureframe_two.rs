//! picture-frame-two.js — Picture frame for two pictures of one size (0.16; `pictureframe` builds the single frame, this file adds the two
//! layouts). Millimetres, z up, the back on z = 0.
//!
//! `layout_solid`: layout `one` (or none) is `frame_solid_with` unchanged; `side` is one frame with two openings and a middle bar `middle_w` wide
//! (window edge to window edge, 0 = twice the lip plus 6) that has the moulding's height and a rabbet on each side; `hinge` is two frames joined along
//! their inner sides by a hinge printed in place, its pin along y. Both need the join/cut booleans (`BoolOps`). `opened_right`, `stand_at`
//! and `stand_range` say how the hinged pair opens and when it stands.

use crate::error::{Error, Res};
use crate::gridbin::BoolOps;
use crate::js;
use crate::pictureframe::{
    BUTTON, Extra, Frame, FrameOpts, FrameRings, FrameSpots, FrameStats, GROUP_MAX_TRIS, MAX_TRIS, TabSpot, button_solids, button_spots,
    buttons_fit, cylinder, frame_solid_with, geom, prism, section_with, tab_spots, volume,
};

type Tri = [[f64; 3]; 3];
type P2 = [f64; 2];

pub const LAYOUTS: &[&str] = &["one", "side", "hinge"];
/// Hinge sizes in mm: knuckle radius, pin radius; knuckles are odd, the least knuckle width.
pub struct Hinge {
    pub r: f64,
    pub pin_r: f64,
    pub min_n: f64,
    pub max_n: f64,
    pub n: f64,
    pub play: f64,
    pub play_min: f64,
    pub play_max: f64,
    pub min_w: f64,
    pub share: f64,
}
pub const HINGE: Hinge =
    Hinge { r: 3.5, pin_r: 1.5, min_n: 3.0, max_n: 15.0, n: 5.0, play: 0.3, play_min: 0.15, play_max: 0.8, min_w: 2.0, share: 0.6 };
/// The pair stands when tipping it over would take at least this angle.
pub const STAND_TIP: f64 = 5.0;

fn refuse(why: &str, msg: &str) -> Error {
    Error::Msg(format!("layout: {why}: {msg}"))
}
fn code(c: &str, msg: &str) -> Error {
    Error::Msg(format!("{c}: {msg}"))
}

/// The options of a two-picture frame: those of one frame, and the layout's.
#[derive(Clone, Debug, Default)]
pub struct TwoOpts {
    pub frame: FrameOpts,
    pub extra: Extra,
    /// None or "one", "side", "hinge"
    pub layout: Option<String>,
    /// the middle bar's width; not above 0 = twice the lip plus 6
    pub middle_w: f64,
    pub hinge_play: Option<f64>,
    pub knuckles: Option<f64>,
    /// the hinge's length; not above 0 = the least of 0.6 of the outer height and the straight side
    pub hinge_l: f64,
}

/// A hinge's measures.
#[derive(Clone, Debug, PartialEq)]
pub struct HingeInfo {
    pub axis_z: f64,
    pub half: f64,
    pub r: f64,
    pub pin_r: f64,
    pub play: f64,
    pub n: f64,
    pub l: f64,
    pub w: f64,
}
/// A run of openings (whole degrees) at which the pair stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub from: i64,
    pub to: i64,
}
#[derive(Clone, Debug)]
pub struct TwoStats {
    pub frame: FrameStats,
    pub middle_w: Option<f64>,
}
/// What `layoutSolid` gives.
#[derive(Clone, Debug)]
pub struct Two {
    pub tris: Vec<Tri>,
    pub stats: TwoStats,
    pub spots: FrameSpots,
    pub rings: FrameRings,
    pub shells: Option<(Vec<Tri>, Vec<Tri>)>,
    pub stand: Option<Run>,
    pub hinge: Option<HingeInfo>,
}

/// `middleWidth(o)`.
pub fn middle_width(o: &TwoOpts) -> f64 {
    if o.middle_w > 0.0 { o.middle_w } else { 2.0 * o.frame.lip + 6.0 }
}
/// `move(tris, dx)`.
pub fn move_x(tris: &[Tri], dx: f64) -> Vec<Tri> {
    tris.iter().map(|t| t.map(|[x, y, z]| [x + dx, y, z])).collect()
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
/// `box(x0, y0, z0, x1, y1, z1)`.
pub fn box_of(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Vec<Tri> {
    prism(&rect(x0, y0, x1, y1), z0, z1)
}
fn extent(tris: &[Tri]) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for t in tris {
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
    }
    (lo, hi)
}
fn check_picture(o: &TwoOpts, has_ops: bool) -> Res<()> {
    let f = &o.frame;
    if !(f.pic_w >= 10.0 && f.pic_w <= 1000.0 && f.pic_h >= 10.0 && f.pic_h <= 1000.0) {
        return Err(code("size", "size"));
    }
    if f.outline != "rect" && f.outline != "rounded" {
        return Err(refuse("two_outline", "two pictures take a rectangle or a rounded rectangle"));
    }
    if o.extra.split {
        return Err(refuse("two_split", "splitting is for one picture"));
    }
    if !has_ops {
        return Err(code("cut", "two pictures need the solid library"));
    }
    Ok(())
}

/// `layoutSolid(o)`.
pub fn layout_solid(o: &TwoOpts, ops: Option<&mut dyn BoolOps>) -> Res<Two> {
    match o.layout.as_deref() {
        None | Some("") | Some("one") => {
            let fr: Frame = frame_solid_with(&o.frame, &o.extra, ops)?;
            Ok(Two {
                tris: fr.tris,
                stats: TwoStats { frame: fr.stats, middle_w: None },
                spots: fr.spots,
                rings: fr.rings,
                shells: None,
                stand: None,
                hinge: None,
            })
        }
        Some("side") => side_solid(o, ops),
        Some("hinge") => hinge_solid(o, ops),
        Some(_) => Err(refuse("x", "unknown layout")),
    }
}

fn finish(tris: Vec<Tri>, mut stats: FrameStats, middle_w: Option<f64>, spots: FrameSpots, rings: FrameRings) -> Res<Two> {
    if tris.len() > MAX_TRIS {
        return Err(code("size", "triangles"));
    }
    let (lo, hi) = extent(&tris);
    stats.width = hi[0] - lo[0];
    stats.depth = hi[1] - lo[1];
    stats.height = hi[2] - lo[2];
    stats.triangles = tris.len();
    stats.volume = volume(&tris) / 1000.0;
    stats.mesh = tris.len() > GROUP_MAX_TRIS;
    Ok(Two { tris, stats: TwoStats { frame: stats, middle_w }, spots, rings, shells: None, stand: None, hinge: None })
}

/* ---------- side by side ---------- */
fn side_solid(o: &TwoOpts, ops: Option<&mut dyn BoolOps>) -> Res<Two> {
    check_picture(o, ops.is_some())?;
    let Some(ops) = ops else { return Err(code("cut", "two pictures need the solid library")) };
    let f = &o.frame;
    let (lip, clear) = (f.lip, f.clear);
    let m = middle_width(o);
    let least = js::max(2.0 * lip + 2.0, 2.0 * (lip + clear) + 0.2);
    if !(m >= least - 1e-9) {
        return Err(refuse("middle", "the middle bar is too narrow for the lips"));
    }
    if !(m <= 200.0) {
        return Err(refuse("middle_wide", "the middle bar is too wide"));
    }
    let with_buttons = o.extra.buttons && f.tabs > 0.0 && buttons_fit(f);
    let play = o.extra.play.unwrap_or(0.3);
    if with_buttons && !(play >= BUTTON.play_min - 1e-9 && play <= BUTTON.play_max + 1e-9) {
        return Err(code("play", "play"));
    }
    let big_o = FrameOpts { pic_w: 2.0 * f.pic_w + m - 2.0 * lip, tabs: 0.0, ..f.clone() };
    let big_x = Extra { twin: true, deep: with_buttons, buttons: false, split: false, ..o.extra.clone() };
    let big = frame_solid_with(&big_o, &big_x, Some(&mut *ops))?;
    let sec = big.rings.sec.clone();
    let g = big.rings.geom.clone();
    let h = f.mould_h;
    let top = extent(&big.tris).1[2];
    let (bw, by, cx, ov) = (m / 2.0 - lip - clear, f.pic_h / 2.0 - lip, m / 2.0 + f.pic_w / 2.0 - lip, 0.5);
    let mut parts: Vec<Vec<Tri>> = vec![
        big.tris.clone(),
        box_of(-bw, -(f.pic_h / 2.0 + clear + ov), 0.0, bw, f.pic_h / 2.0 + clear + ov, sec.depth + 0.2),
        box_of(-m / 2.0, -(by + ov), sec.depth, m / 2.0, by + ov, js::min(h, top)),
    ];
    if g.kind == "rounded" {
        // the corners beside the middle bar are rounded like the outer ones: a square less a quarter round, at the window and at the step
        let (r, rw, rr) = (g.r, g.r - lip, g.r + clear);
        let zw = sec.pts.iter().filter(|p| p[0].abs() < 1e-9).map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        for sx in [-1.0, 1.0] {
            for sy in [-1.0, 1.0] {
                let c = [sx * (m / 2.0 + rw), sy * (f.pic_h / 2.0 - r)];
                let mut corner = |wall_x: f64, wall_y: f64, rad: f64, z0: f64, z1: f64| -> Res<Vec<Tri>> {
                    let b = box_of(
                        js::min(c[0], wall_x - sx * ov),
                        js::min(c[1], wall_y + sy * ov),
                        z0,
                        js::max(c[0], wall_x - sx * ov),
                        js::max(c[1], wall_y + sy * ov),
                        z1,
                    );
                    ops.cut(&b, &cylinder([c[0], c[1], z0 - 1.0], [c[0], c[1], z1 + 1.0], rad, 64))
                };
                let first = corner(sx * (m / 2.0), sy * by, rw, sec.depth, zw)?;
                let second = corner(sx * bw, sy * (f.pic_h / 2.0 + clear), rr, 0.0, sec.depth + 0.2)?;
                parts.push(first);
                parts.push(second);
            }
        }
    }
    let mut tris = ops.join(&parts)?;

    // tabs and turn buttons per opening: along the bottom and the top, and twice as many on the outer side (the middle bar is too narrow for them)
    let open = f.clone();
    let open_x = Extra { buttons: with_buttons, split: false, deep: with_buttons, ..o.extra.clone() };
    let go = geom(&open)?;
    let so = section_with(&open, &open_x)?;
    let cnt = js::max(1.0, js::round(f.tabs)) as i64;
    let back_w = f.mould_w - so.sr;
    let openings = [(-cx, -1.0), (cx, 1.0)];
    let mut spots = big.spots.clone();
    let (mut buttons, mut buttons_left) = (0usize, 0usize);
    if f.tabs > 0.0 && !with_buttons {
        let l = js::min(8.0, back_w - 3.0);
        let wtab = 14.0;
        let d = js::min(2.0, so.z0 - 1.0);
        if !(l >= 3.0 && d >= 0.8) {
            return Err(code("tabs", "tabs"));
        }
        let t = so.sr + 1.0 + l / 2.0 - lip;
        spots.tabs = Vec::new();
        for (dx, side) in openings {
            let once = tab_spots(&go, &open, t, cnt, wtab)?;
            let twice = tab_spots(&go, &open, t, 2 * cnt, wtab)?;
            let list: Vec<TabSpot> =
                once.iter().filter(|sp| sp.ny != 0.0).chain(twice.iter().filter(|sp| sp.nx == side)).cloned().collect();
            for (i, sp) in list.iter().enumerate() {
                let e = 0.12 * (i as i64 % (2 * cnt)) as f64;
                let (x, y) = (sp.x + sp.nx * e + dx, sp.y + sp.ny * e);
                let ex = [-sp.ny, sp.nx];
                let poly: Vec<P2> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
                    .iter()
                    .map(|[a, b]| [x + sp.nx * b * l / 2.0 + ex[0] * a * wtab / 2.0, y + sp.ny * b * l / 2.0 + ex[1] * a * wtab / 2.0])
                    .collect();
                tris = ops.cut(&tris, &prism(&poly, -1.0, d))?;
                spots.tabs.push(TabSpot { x, y, nx: sp.nx, ny: sp.ny });
            }
        }
    }
    if with_buttons {
        spots.buttons = Vec::new();
        let mut bars: Vec<Vec<Tri>> = Vec::new();
        for (dx, side) in openings {
            let hangs: Vec<_> = big.spots.hangs.iter().map(|h| crate::pictureframe::HangSpot { x: h.x - dx, ..h.clone() }).collect();
            let c = cnt as usize;
            let plan = if side > 0.0 { [c, 2 * c, c, 0] } else { [c, 0, c, 2 * c] };
            let got = button_spots(&go, &open, false, &so, play, &hangs, Some(plan));
            buttons += got.spots.len();
            buttons_left += got.left;
            for b0 in &got.spots {
                let b = TabSpot { x: b0.x + dx, ..b0.clone() };
                let ms = button_solids(&b, play, &mut *ops)?;
                let cut = ops.cut(&tris, &ms.pocket)?;
                tris = ops.join(&[cut, ms.pin, ms.head])?;
                bars.push(ms.bar);
                spots.buttons.push(b);
            }
        }
        for b in bars {
            tris.extend(b);
        }
    } else if o.extra.buttons && f.tabs > 0.0 {
        buttons_left = 8 * cnt as usize;
    }
    let stats = FrameStats {
        rabbet_depth: sec.depth,
        rabbet_w: f.pic_w + 2.0 * clear,
        rabbet_h: f.pic_h + 2.0 * clear,
        window_w: f.pic_w - 2.0 * lip,
        window_h: f.pic_h - 2.0 * lip,
        buttons,
        buttons_left,
        buttons_narrow: o.extra.buttons && f.tabs > 0.0 && !with_buttons,
        back_w,
        ..big.stats.clone()
    };
    finish(tris, stats, Some(m), spots, big.rings)
}

/* ---------- hinged ---------- */
/// A convex outline in (x, z) drawn out along y from y0 to y1.
fn along_y(poly: &[P2], y0: f64, y1: f64) -> Vec<Tri> {
    prism(poly, y0, y1).iter().map(|t| [t[0], t[2], t[1]].map(|p| [p[0], p[2], p[1]])).collect()
}
/// A knuckle's column: from the plate up to the pin, half round over it, joined to the frame side at x = `wall` (dir −1 left, +1 right).
fn column(wall: f64, dir: f64, axis_z: f64, y0: f64, y1: f64) -> Vec<Tri> {
    let (r, seg) = (HINGE.r, 12);
    let mut p: Vec<P2> = vec![[wall, 0.0], [-dir * r, 0.0]];
    for i in 0..=seg {
        let a = (core::f64::consts::PI * i as f64) / seg as f64;
        p.push([-dir * r * a.cos(), axis_z + r * a.sin()]);
    }
    p.push([wall, axis_z]);
    along_y(&p, y0, y1)
}

fn hinge_solid(o: &TwoOpts, ops: Option<&mut dyn BoolOps>) -> Res<Two> {
    check_picture(o, ops.is_some())?;
    let Some(ops) = ops else { return Err(code("cut", "two pictures need the solid library")) };
    let f = &o.frame;
    if o.extra.hangers.as_deref().unwrap_or("none") != "none" || f.hang {
        return Err(refuse("hinge_hang", "a hinged pair stands; it takes no hangers"));
    }
    let play = o.hinge_play.unwrap_or(HINGE.play);
    let n = o.knuckles.unwrap_or(HINGE.n);
    if !(play >= HINGE.play_min - 1e-9 && play <= HINGE.play_max + 1e-9) {
        return Err(refuse("hinge_play", "the hinge play is out of range"));
    }
    if !(n.is_finite() && n.fract() == 0.0 && n >= HINGE.min_n && n <= HINGE.max_n && n % 2.0 == 1.0) {
        return Err(refuse("knuckles", "an odd number of knuckles from 3 to 15"));
    }
    let one_o = FrameOpts { hang: false, ..f.clone() };
    let one_x = Extra { hangers: Some("none".into()), split: false, ..o.extra.clone() };
    let one = frame_solid_with(&one_o, &one_x, Some(&mut *ops))?;
    let g = one.rings.geom.clone();
    let wo = f.pic_w / 2.0 - f.lip + f.mould_w;
    let outer_h = f.pic_h + 2.0 * (f.mould_w - f.lip);
    let straight = if g.kind == "rounded" { 2.0 * (g.b - g.r) } else { outer_h - 2.0 };
    let l = if o.hinge_l > 0.0 { o.hinge_l } else { js::min(HINGE.share * outer_h, straight) };
    if !(l <= straight + 1e-9) {
        return Err(refuse("hinge_long", "the hinge is longer than the straight side"));
    }
    let w = (l - (n - 1.0) * play) / n;
    if !(w >= HINGE.min_w - 1e-9) {
        return Err(refuse("hinge_short", "the hinge is too short for its knuckles"));
    }
    let axis_z = extent(&one.tris).1[2];
    let (half, ov) = (HINGE.r + play, 0.5);
    let off = half + wo;
    let at = |i: f64| {
        let y0 = -l / 2.0 + i * (w + play);
        (y0, y0 + w)
    };
    let mut left: Vec<Vec<Tri>> = vec![move_x(&one.tris, -off)];
    let mut right: Vec<Vec<Tri>> = vec![move_x(&one.tris, off)];
    for i in 0..n as i64 {
        let (y0, y1) = at(i as f64);
        if i % 2 == 0 {
            left.push(column(-half - ov, -1.0, axis_z, y0, y1));
        } else {
            right.push(column(half + ov, 1.0, axis_z, y0, y1));
        }
    }
    left.push(cylinder([0.0, -l / 2.0 + 0.2, axis_z], [0.0, l / 2.0 - 0.2, axis_z], HINGE.pin_r, 24));
    let a = ops.join(&left)?;
    // the bore is drawn round the outside of its circle, so the gap to the pin is never under the play
    let rj = ops.join(&right)?;
    let b = ops.cut(
        &rj,
        &cylinder(
            [0.0, -l / 2.0 - 1.0, axis_z],
            [0.0, l / 2.0 + 1.0, axis_z],
            (HINGE.pin_r + play) / (core::f64::consts::PI / 24.0).cos(),
            24,
        ),
    )?;
    let stand = stand_range(&a, &b, axis_z);
    let s = one.stats.clone();
    let stats = FrameStats { buttons: 2 * s.buttons, buttons_left: 2 * s.buttons_left, ..s };
    let all: Vec<Tri> = a.iter().chain(b.iter()).copied().collect();
    let mut r = finish(all, stats, None, one.spots, one.rings)?;
    r.shells = Some((a, b));
    r.stand = stand;
    r.hinge = Some(HingeInfo { axis_z, half, r: HINGE.r, pin_r: HINGE.pin_r, play, n, l, w });
    Ok(r)
}

fn turn_xz(x: f64, z: f64, axis_z: f64, th: f64) -> P2 {
    [x * th.cos() - (z - axis_z) * th.sin(), axis_z + x * th.sin() + (z - axis_z) * th.cos()]
}
/// `openedRight(res, opening)`: the right frame with the pair opened `opening` degrees (180 = flat as printed, 0 = the fronts together).
pub fn opened_right(shell_b: &[Tri], axis_z: f64, opening: f64) -> Vec<Tri> {
    let th = ((180.0 - opening) * core::f64::consts::PI) / 180.0;
    shell_b
        .iter()
        .map(|t| {
            t.map(|[x, y, z]| {
                let [nx, nz] = turn_xz(x, z, axis_z, th);
                [nx, y, nz]
            })
        })
        .collect()
}

/// `massOf(tris)`: volume, and centre of mass, of a closed skin.
pub fn mass_of(tris: &[Tri]) -> (f64, [f64; 3]) {
    let mut v = 0.0;
    let mut c = [0.0f64; 3];
    for [a, b, d] in tris {
        let k = (a[0] * (b[1] * d[2] - b[2] * d[1]) + a[1] * (b[2] * d[0] - b[0] * d[2]) + a[2] * (b[0] * d[1] - b[1] * d[0])) / 6.0;
        v += k;
        for i in 0..3 {
            c[i] += (k * (a[i] + b[i] + d[i])) / 4.0;
        }
    }
    (v, c.map(|x| x / v))
}

fn hull(p: &[P2]) -> Vec<P2> {
    let mut s: Vec<P2> = p.to_vec();
    s.sort_by(|a, b| {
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
    let rev: Vec<P2> = s.iter().rev().copied().collect();
    let mut out = half(&s);
    out.extend(half(&rev));
    out
}
/// How far p lies inside the counter-clockwise convex polygon (negative outside).
fn inside(p: P2, h: &[P2]) -> f64 {
    let mut d = f64::INFINITY;
    for i in 0..h.len() {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l > 1e-9 {
            d = js::min(d, ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / l);
        }
    }
    d
}
/// What `standAt` says about the pair at one opening.
#[derive(Clone, Debug, PartialEq)]
pub struct StandAt {
    pub com: P2,
    pub footprint: Vec<P2>,
    pub height: f64,
    pub margin: f64,
    pub depth: f64,
    pub stands: bool,
}
/// `standAt(a, b, axisZ, opening)`: the footprint and centre of mass, seen from above, of the pair standing on its bottom edges and opened `opening` degrees.
pub fn stand_at(a: &[Tri], b: &[Tri], axis_z: f64, opening: f64) -> StandAt {
    let th = ((180.0 - opening) / 2.0) * (core::f64::consts::PI / 180.0);
    let ymin = js::min(extent(a).0[1], extent(b).0[1]);
    let (va, ca) = mass_of(a);
    let (vb, cb) = mass_of(b);
    let pa = turn_xz(ca[0], ca[2], axis_z, -th);
    let pb = turn_xz(cb[0], cb[2], axis_z, th);
    let v = va + vb;
    let com = [(pa[0] * va + pb[0] * vb) / v, (pa[1] * va + pb[1] * vb) / v];
    let height = (ca[1] * va + cb[1] * vb) / v - ymin;
    let mut foot: Vec<P2> = Vec::new();
    for (tris, sign) in [(a, -1.0), (b, 1.0)] {
        for t in tris {
            for p in t {
                if p[1] < ymin + 1e-3 {
                    foot.push(turn_xz(p[0], p[2], axis_z, sign * th));
                }
            }
        }
    }
    let h = hull(&foot);
    let margin = height * ((STAND_TIP * core::f64::consts::PI) / 180.0).tan();
    let d = inside(com, &h);
    StandAt { com, footprint: h, height, margin, depth: d, stands: d >= margin }
}
/// `standRange(a, b, axisZ)`: the widest run of openings (whole degrees, 0 to 180) at which the pair stands; None when it never does.
pub fn stand_range(a: &[Tri], b: &[Tri], axis_z: f64) -> Option<Run> {
    let (mut best, mut run): (Option<Run>, Option<Run>) = (None, None);
    let ymin = js::min(extent(a).0[1], extent(b).0[1]);
    let (va, ca) = mass_of(a);
    let (vb, cb) = mass_of(b);
    let v = va + vb;
    let height = (ca[1] * va + cb[1] * vb) / v - ymin;
    let low =
        |tris: &[Tri]| -> Vec<P2> { hull(&tris.iter().flatten().filter(|p| p[1] < ymin + 1e-3).map(|p| [p[0], p[2]]).collect::<Vec<_>>()) };
    let (fa, fb) = (low(a), low(b));
    let margin = height * ((STAND_TIP * core::f64::consts::PI) / 180.0).tan();
    for w in 0..=180i64 {
        let th = ((180 - w) as f64 / 2.0) * (core::f64::consts::PI / 180.0);
        let pa = turn_xz(ca[0], ca[2], axis_z, -th);
        let pb = turn_xz(cb[0], cb[2], axis_z, th);
        let com = [(pa[0] * va + pb[0] * vb) / v, (pa[1] * va + pb[1] * vb) / v];
        let pts: Vec<P2> =
            fa.iter().map(|[x, z]| turn_xz(*x, *z, axis_z, -th)).chain(fb.iter().map(|[x, z]| turn_xz(*x, *z, axis_z, th))).collect();
        let h = hull(&pts);
        if inside(com, &h) >= margin {
            run = Some(match run {
                Some(r) if r.to == w - 1 => Run { from: r.from, to: w },
                _ => Run { from: w, to: w },
            });
            if let Some(r) = run
                && best.is_none_or(|b| r.to - r.from > b.to - b.from)
            {
                best = Some(r);
            }
        } else {
            run = None;
        }
    }
    best
}
