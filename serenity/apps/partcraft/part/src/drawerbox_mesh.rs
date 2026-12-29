//! drawerbox-mesh.js (0.17.0): the mesh kernel's Drawer box (the data, sizes and checks are in `drawerbox`). `drawer_solid(f, lib)` → the solid, its
//! named faces, its facts. Both pieces are built in the box's own frame (x across, y depth with the front at -y, z up), then laid out for the Show choice:
//! in their print positions (box on its back, drawer on its floor) or in place. Every face is declared: planes and cylinders, each moved with its piece.

use crate::drawerbox::{BAR_T, BOW_T, DrawerGeom, drawer_geometry, knob_shape, pull_place};
use crate::hw_lib::{Lib, P2, extrude};
use crate::js;
use crate::jv;
use crate::vec::{V3, norm};
use cc_manifold::{CrossSection, Manifold};
use serde_json::{Value, json};

const C: f64 = std::f64::consts::FRAC_1_SQRT_2;
const P: f64 = std::f64::consts::PI;

enum Face {
    Plane(V3, V3),
    Cyl(V3, V3, f64),
}
#[derive(Clone, Copy, PartialEq)]
enum Piece {
    Box,
    Drawer,
}
#[derive(Clone, Copy)]
enum How {
    Print(Piece),
    Place,
}

/// What `drawerSolid` returns.
pub struct Drawer {
    pub m: Manifold,
    pub info: Value,
    /// Where an Insert tray finds the drawer (0.16 MW.1728): none when only the box is shown.
    pub drawer_at: Option<V3>,
    pub parts: (Manifold, Manifold),
    faces: Vec<(Piece, String, Face)>,
    items: Vec<(Piece, How, f64)>,
    h: f64,
    d: f64,
    ym: f64,
    tray_z0: f64,
    id: String,
}

impl Drawer {
    /// `surfs(at, dir)`: the named faces of the placed pieces, as tool surfaces.
    pub fn surfs(&self, at: &dyn Fn(V3) -> V3, dir: &dyn Fn(V3) -> V3) -> Vec<Value> {
        let pt = |how: How, v: V3, dx: f64| -> V3 {
            match how {
                How::Print(Piece::Box) => [v[0] + dx, v[2] - self.h / 2.0, self.d / 2.0 - v[1]],
                How::Print(Piece::Drawer) => [v[0] + dx, v[1] - self.ym, v[2] - self.tray_z0],
                How::Place => [v[0] + dx, v[1], v[2]],
            }
        };
        let dr = |how: How, v: V3| -> V3 {
            match how {
                How::Print(Piece::Box) => [v[0], v[2], -v[1]],
                _ => v,
            }
        };
        let mut out = Vec::new();
        for (piece, how, dx) in &self.items {
            for (p, name, f) in &self.faces {
                if p != piece {
                    continue;
                }
                let tag = if *piece == Piece::Box { "box" } else { "drawer" };
                let full = format!("{}.{tag}:{name}", self.id);
                out.push(match f {
                    Face::Plane(n, o) => json!({"name": full, "type": "plane", "n": norm(dir(dr(*how, *n))), "o": at(pt(*how, *o, *dx))}),
                    Face::Cyl(o, d, r) => {
                        json!({"name": full, "type": "cylinder", "axis": {"o": at(pt(*how, *o, *dx)), "d": norm(dir(dr(*how, *d)))}, "r": jv::num(*r)})
                    }
                });
            }
        }
        out
    }
}

fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, n: usize) -> Vec<P2> {
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / n as f64;
            [cx + r * js::cos(a), cy + r * js::sin(a)]
        })
        .collect()
}
fn area(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s
}
fn ccw(p: &[P2]) -> Vec<P2> {
    if area(p) < 0.0 { p.iter().rev().copied().collect() } else { p.to_vec() }
}
fn cs(pts: &[P2]) -> CrossSection {
    CrossSection::new(&[ccw(pts)], cc_manifold::FillRule::Positive)
}
fn bx(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Manifold {
    Manifold::cube([x1 - x0, y1 - y0, z1 - z0], false).translate([x0, y0, z0])
}
/// (x, y) pushed up from z0 to z1.
fn up_z(pts: &[P2], z0: f64, z1: f64) -> Manifold {
    extrude(&cs(pts), z1 - z0).translate([0.0, 0.0, z0])
}
/// (x, z) pushed from y0 to y1.
fn along_y(pts: &[P2], y0: f64, y1: f64) -> Manifold {
    extrude(&cs(pts), y1 - y0).rotate(90.0, 0.0, 0.0).translate([0.0, y1, 0.0])
}
/// (y, z) pushed from x0 to x1.
fn along_x(pts: &[P2], x0: f64, x1: f64) -> Manifold {
    extrude(&cs(pts), x1 - x0).rotate(90.0, 0.0, 90.0).translate([x0, 0.0, 0.0])
}

/// One rail's place: under (a rail from the box's floor at x) or on a side (s = -1 or 1).
struct Place {
    i: usize,
    under: Option<f64>,
    side: f64,
    rail_z: f64,
    in_w: f64,
    bottom: f64,
}
impl Place {
    fn at(&self, d: f64, w: f64, y: f64) -> V3 {
        match self.under {
            Some(x) => [x + w, y, self.bottom + d],
            None => [self.side * (self.in_w / 2.0 - d), y, self.rail_z + w],
        }
    }
    fn axis(&self) -> V3 {
        if self.under.is_some() { [0.0, 0.0, 1.0] } else { [-self.side, 0.0, 0.0] }
    }
    fn axis_index(&self) -> usize {
        if self.under.is_some() { 2 } else { 0 }
    }
}

/// `drawerSolid(f, { M, T, res })`.
pub fn drawer_solid(f: &Value, lib: &Lib) -> Drawer {
    let res = lib.res as f64;
    let e = lib.e;
    let g: DrawerGeom = drawer_geometry(f);
    let (w, d, h, in_w, c) = (g.w, g.d, g.h, g.in_w, g.c);
    let n = |k: &str| jv::n(f, k);
    let q = js::max(4.0, js::round(res / 4.0)) as usize;
    let mut faces: Vec<(Piece, String, Face)> = Vec::new();
    let plane = |faces: &mut Vec<(Piece, String, Face)>, piece: Piece, name: &str, nn: V3, o: V3| {
        faces.push((piece, name.to_string(), Face::Plane(nn, o)))
    };
    let cyl = |faces: &mut Vec<(Piece, String, Face)>, piece: Piece, name: &str, o: V3, dd: V3, r: f64| {
        faces.push((piece, name.to_string(), Face::Cyl(o, dd, r)))
    };
    let (front, tray) = (g.front, g.tray);
    let (rail_h, rail_y0, rail_y1) = (g.rail[0], g.rail[3], g.rail[4]);
    let stop = g.stop;

    // the box: a rounded prism along y, open at the front, closed at the back
    let r = n("radius");
    let outline: Vec<P2> = if r > 0.0 {
        let mut o = arc(w / 2.0 - r, r, r, -P / 2.0, 0.0, q);
        o.extend(arc(w / 2.0 - r, h - r, r, 0.0, P / 2.0, q));
        o.extend(arc(-w / 2.0 + r, h - r, r, P / 2.0, P, q));
        o.extend(arc(-w / 2.0 + r, r, r, P, 1.5 * P, q));
        o
    } else {
        vec![[-w / 2.0, 0.0], [w / 2.0, 0.0], [w / 2.0, h], [-w / 2.0, h]]
    };
    let (bottom, wall, top_t) = (n("bottom"), n("wall"), n("topT"));
    let mut bxm =
        along_y(&outline, -d / 2.0, d / 2.0).subtract(&bx(-in_w / 2.0, -d / 2.0 - e, bottom, in_w / 2.0, d / 2.0 - wall, h - top_t));
    let box_planes: [(&str, V3, V3); 11] = [
        ("outleft", [-1.0, 0.0, 0.0], [-w / 2.0, 0.0, 0.0]),
        ("outright", [1.0, 0.0, 0.0], [w / 2.0, 0.0, 0.0]),
        ("under", [0.0, 0.0, -1.0], [0.0, 0.0, 0.0]),
        ("top", [0.0, 0.0, 1.0], [0.0, 0.0, h]),
        ("front", [0.0, -1.0, 0.0], [0.0, -d / 2.0, 0.0]),
        ("back", [0.0, 1.0, 0.0], [0.0, d / 2.0, 0.0]),
        ("inleft", [1.0, 0.0, 0.0], [-in_w / 2.0, 0.0, 0.0]),
        ("inright", [-1.0, 0.0, 0.0], [in_w / 2.0, 0.0, 0.0]),
        ("floor", [0.0, 0.0, 1.0], [0.0, 0.0, bottom]),
        ("ceiling", [0.0, 0.0, -1.0], [0.0, 0.0, h - top_t]),
        ("inback", [0.0, -1.0, 0.0], [0.0, d / 2.0 - wall, 0.0]),
    ];
    for (nm, nn, o) in box_planes {
        plane(&mut faces, Piece::Box, nm, nn, o);
    }
    if r > 0.0 {
        for (i, x, z) in [(0, w / 2.0 - r, r), (1, w / 2.0 - r, h - r), (2, -w / 2.0 + r, h - r), (3, -w / 2.0 + r, r)] {
            cyl(&mut faces, Piece::Box, &format!("corner:{i}"), [x, 0.0, z], [0.0, 1.0, 0.0], r);
        }
    }

    // the rails, part of the box: V rails whose flanks lean 45 degrees; the stop's pyramid near their front end
    let mut groove_cuts: Vec<Manifold> = Vec::new();
    let mut notches: Vec<Manifold> = Vec::new();
    let gapex = rail_h + c * std::f64::consts::SQRT_2;
    let rails_under = jv::s(f, "rails") == "under";
    let places: Vec<Place> = if rails_under {
        g.rail_xs
            .map(|xs| xs.iter().enumerate().map(|(i, x)| Place { i, under: Some(*x), side: 0.0, rail_z: 0.0, in_w, bottom }).collect())
            .unwrap_or_default()
    } else {
        [-1.0, 1.0]
            .iter()
            .enumerate()
            .map(|(i, s)| Place { i, under: None, side: *s, rail_z: g.rail_z.unwrap_or(f64::NAN), in_w, bottom })
            .collect()
    };
    let pyramid = |faces: &mut Vec<(Piece, String, Face)>, piece: Piece, name: &str, centre: V3, axis: V3, s: f64, base: f64| -> Manifold {
        let i = axis.iter().position(|v| *v != 0.0).unwrap_or(0);
        let sg = axis[i];
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let at = |u: f64, v: f64, w: f64| -> V3 {
            let mut p = [0.0; 3];
            p[i] = base + sg * w;
            p[j] = centre[j] + u;
            p[k] = centre[k] + v;
            p
        };
        let apex = at(0.0, 0.0, s);
        for (nm, a, sign) in [("a", j, 1.0), ("b", j, -1.0), ("c", k, 1.0), ("d", k, -1.0)] {
            let mut nrm = [0.0; 3];
            nrm[i] = sg * C;
            nrm[a] = sign * C;
            plane(faces, piece, &format!("{name}:{nm}"), nrm, apex);
        }
        let mut bn = [0.0; 3];
        bn[i] = -sg;
        plane(faces, piece, &format!("{name}:base"), bn, at(0.0, 0.0, 0.0));
        Manifold::hull_points(&[at(-s, -s, 0.0), at(s, -s, 0.0), at(s, s, 0.0), at(-s, s, 0.0), apex])
    };
    for pl in &places {
        let prism = |d_apex: f64, d_base: f64, y0: f64, y1: f64| -> Manifold {
            let half = d_apex - d_base;
            let pts = [pl.at(d_base, -half, 0.0), pl.at(d_apex, 0.0, 0.0), pl.at(d_base, half, 0.0)];
            let xz: Vec<P2> = pts.iter().map(|p| [p[0], p[2]]).collect();
            along_y(&xz, y0, y1)
        };
        bxm = bxm.add(&prism(rail_h, -e, rail_y0, rail_y1 + e));
        let flank = |faces: &mut Vec<(Piece, String, Face)>, piece: Piece, name: &str, d_apex: f64, side: f64| {
            let apex = pl.at(d_apex, 0.0, 0.0);
            let o0 = pl.at(0.0, 0.0, 0.0);
            let (u1, a1) = (pl.at(1.0, 0.0, 0.0), pl.at(0.0, 1.0, 0.0));
            let nv: V3 = std::array::from_fn(|k| C * ((u1[k] - o0[k]) + side * (a1[k] - o0[k])));
            plane(faces, piece, name, nv, apex);
        };
        for s in [-1.0, 1.0] {
            flank(&mut faces, Piece::Box, &format!("rail:{}:{}", pl.i, if s < 0.0 { 0 } else { 1 }), rail_h, s);
        }
        plane(&mut faces, Piece::Box, &format!("rail:{}:end", pl.i), [0.0, -1.0, 0.0], pl.at(0.0, 0.0, rail_y0));
        groove_cuts.push(prism(gapex, c - 0.05, tray[3], tray[4] + 1.0));
        for s in [-1.0, 1.0] {
            flank(&mut faces, Piece::Drawer, &format!("groove:{}:{}", pl.i, if s < 0.0 { 0 } else { 1 }), gapex, s);
        }
        if let Some([s, sbh, ya, yb, _]) = stop {
            let zb = rail_h + sbh - s;
            let centre = pl.at(0.0, 0.0, ya);
            let ai = pl.axis_index();
            let base = pl.at(zb, 0.0, ya)[ai];
            bxm = bxm.add(&pyramid(&mut faces, Piece::Box, &format!("stop:{}", pl.i), centre, pl.axis(), s, base));
            let apex_d = rail_h + sbh + c * std::f64::consts::SQRT_2;
            let base_d = c - 0.05;
            let sn = apex_d - base_d;
            for (k, y) in [("closed", ya), ("out", yb)] {
                let base = pl.at(base_d, 0.0, y)[ai];
                notches.push(pyramid(&mut faces, Piece::Drawer, &format!("notch:{}:{k}", pl.i), pl.at(0.0, 0.0, y), pl.axis(), sn, base));
            }
        }
    }

    // the drawer's tray
    let (tx, wt) = (tray[0], n("drWall"));
    let (tz0, tz1, ty0, ty1) = (tray[1], tray[2], tray[3], tray[4]);
    let dr_floor = n("drFloor");
    let mut dr = bx(-tx, ty0, tz0, tx, ty1, tz1).subtract(&bx(-tx + wt, ty0 + wt, tz0 + dr_floor, tx - wt, ty1 - wt, tz1 + e));
    let tray_planes: [(&str, V3, V3); 10] = [
        ("left", [-1.0, 0.0, 0.0], [-tx, 0.0, 0.0]),
        ("right", [1.0, 0.0, 0.0], [tx, 0.0, 0.0]),
        ("under", [0.0, 0.0, -1.0], [0.0, 0.0, tz0]),
        ("rim", [0.0, 0.0, 1.0], [0.0, 0.0, tz1]),
        ("rear", [0.0, 1.0, 0.0], [0.0, ty1, 0.0]),
        ("inleft", [1.0, 0.0, 0.0], [-tx + wt, 0.0, 0.0]),
        ("inright", [-1.0, 0.0, 0.0], [tx - wt, 0.0, 0.0]),
        ("infloor", [0.0, 0.0, 1.0], [0.0, 0.0, tz0 + dr_floor]),
        ("infront", [0.0, 1.0, 0.0], [0.0, ty0 + wt, 0.0]),
        ("inrear", [0.0, -1.0, 0.0], [0.0, ty1 - wt, 0.0]),
    ];
    for (nm, nn, o) in tray_planes {
        plane(&mut faces, Piece::Drawer, nm, nn, o);
    }

    // the front plate
    let (fy0, fy1, fx, fz0, fz1) = (front[0], front[1], front[2], front[3], front[4]);
    let front_style = jv::s(f, "frontStyle");
    let plate = if front_style == "bevel" {
        let b = n("bevelW");
        let mut pts: Vec<V3> = Vec::new();
        for (y, i) in [(fy0, b), (fy0 + b, 0.0), (fy1 + e, 0.0)] {
            for x in [-fx + i, fx - i] {
                for z in [fz0 + i, fz1 - i] {
                    pts.push([x, y, z]);
                }
            }
        }
        let m = Manifold::hull_points(&pts);
        plane(&mut faces, Piece::Drawer, "bevel:left", [-C, -C, 0.0], [-fx, fy0 + b, 0.0]);
        plane(&mut faces, Piece::Drawer, "bevel:right", [C, -C, 0.0], [fx, fy0 + b, 0.0]);
        plane(&mut faces, Piece::Drawer, "bevel:bottom", [0.0, -C, -C], [0.0, fy0 + b, fz0]);
        plane(&mut faces, Piece::Drawer, "bevel:top", [0.0, -C, C], [0.0, fy0 + b, fz1]);
        m
    } else {
        bx(-fx, fy0, fz0, fx, fy1 + e, fz1)
    };
    let front_planes: [(&str, V3, V3); 6] = [
        ("face", [0.0, -1.0, 0.0], [0.0, fy0, 0.0]),
        ("inside", [0.0, 1.0, 0.0], [0.0, fy1, 0.0]),
        ("edgeleft", [-1.0, 0.0, 0.0], [-fx, 0.0, 0.0]),
        ("edgeright", [1.0, 0.0, 0.0], [fx, 0.0, 0.0]),
        ("edgebottom", [0.0, 0.0, -1.0], [0.0, 0.0, fz0]),
        ("edgetop", [0.0, 0.0, 1.0], [0.0, 0.0, fz1]),
    ];
    for (nm, nn, o) in front_planes {
        plane(&mut faces, Piece::Drawer, nm, nn, o);
    }
    dr = dr.add(&plate);
    if front_style == "frame" {
        let (fd, xf) = (n("frameD"), fx - n("frameW"));
        let (lo, hi) = (fz0 + n("frameW"), fz1 - n("frameW"));
        dr = dr.subtract(&along_x(&[[fy0 - e, lo], [fy0 + fd, lo], [fy0 + fd, hi - fd], [fy0 - e, hi + e]], -xf, xf));
        plane(&mut faces, Piece::Drawer, "field", [0.0, -1.0, 0.0], [0.0, fy0 + fd, 0.0]);
        plane(&mut faces, Piece::Drawer, "field:left", [1.0, 0.0, 0.0], [-xf, 0.0, 0.0]);
        plane(&mut faces, Piece::Drawer, "field:right", [-1.0, 0.0, 0.0], [xf, 0.0, 0.0]);
        plane(&mut faces, Piece::Drawer, "field:bottom", [0.0, 0.0, 1.0], [0.0, 0.0, lo]);
        plane(&mut faces, Piece::Drawer, "field:top", [0.0, -C, -C], [0.0, fy0, hi]);
    }
    for cut in &groove_cuts {
        dr = dr.subtract(cut);
    }
    for cut in &notches {
        dr = dr.subtract(cut);
    }

    // the pull, on the face of the front (the field's face when framed)
    let fy = g.face_y;
    let pull = jv::s(f, "pull");
    let p: Option<Value> = if pull == "none" { None } else { Some(pull_place(f, &g)).filter(|v| !v.is_null()) };
    let pn = |k: &str| p.as_ref().map_or(f64::NAN, |v| jv::n(v, k));
    if pull == "knob" {
        let k = knob_shape(f);
        let nres = js::max(12.0, res) as i32;
        let profile: Vec<P2> = vec![[0.0, -k.root], [k.rn, -k.root], [k.rn, k.ln], [k.rh, k.ln], [k.rh, k.ln + k.ht], [0.0, k.ln + k.ht]];
        let turned = Manifold::revolve(&cs(&profile).to_polygons(), nres, 360.0).rotate(45.0, 0.0, 0.0).translate([0.0, fy, pn("root")]);
        dr = dr.add(&turned.intersect(&bx(-k.rh - 1.0, fy - k.reach - 2.0, pn("lo") - k.rh - 2.0, k.rh + 1.0, fy + 0.5, pn("hi") + 1.0)));
        let axis = [0.0, -C, C];
        let along = |s: f64| [0.0, fy - s * C, pn("root") + s * C];
        cyl(&mut faces, Piece::Drawer, "knob:neck", along(0.0), axis, k.rn);
        cyl(&mut faces, Piece::Drawer, "knob:head", along(0.0), axis, k.rh);
        plane(&mut faces, Piece::Drawer, "knob:under", [0.0, C, -C], along(k.ln));
        plane(&mut faces, Piece::Drawer, "knob:end", axis, along(k.ln + k.ht));
    } else if pull == "bar" || pull == "bow" {
        let bow = pull == "bow";
        let (a, out, top) = (n("pullLen") / 2.0, pn("out"), pn("hi"));
        let plo = pn("lo");
        let plan = if bow {
            let rr = (a * a + out * out) / (2.0 * out);
            let cy = fy - (out - rr);
            let ring = |r2: f64| {
                arc(
                    0.0,
                    cy,
                    r2,
                    -P / 2.0 - js::acos(js::max(-1.0, js::min(1.0, (rr - out - 0.5) / r2))),
                    -P / 2.0 + js::acos(js::max(-1.0, js::min(1.0, (rr - out - 0.5) / r2))),
                    4 * q,
                )
            };
            let (outer, inner) = (ring(rr), ring(rr - BOW_T));
            cyl(&mut faces, Piece::Drawer, "bow:outer", [0.0, cy, 0.0], [0.0, 0.0, 1.0], rr);
            cyl(&mut faces, Piece::Drawer, "bow:inner", [0.0, cy, 0.0], [0.0, 0.0, 1.0], rr - BOW_T);
            plane(&mut faces, Piece::Drawer, "bow:cut", [0.0, 1.0, 0.0], [0.0, fy + 0.5, 0.0]);
            up_z(&outer, plo - 1.0, top).subtract(&up_z(&inner, plo - 1.0 - e, top + e))
        } else {
            let plan = up_z(&[[-a, fy - out], [a, fy - out], [a, fy + 0.5], [-a, fy + 0.5]], plo - 1.0, top).subtract(&up_z(
                &[[-a + BAR_T, fy - n("pullClear")], [a - BAR_T, fy - n("pullClear")], [a - BAR_T, fy + 1.0], [-a + BAR_T, fy + 1.0]],
                plo - 1.0 - e,
                top + e,
            ));
            for s in [-1.0, 1.0] {
                let t = if s < 0.0 { 0 } else { 1 };
                plane(&mut faces, Piece::Drawer, &format!("bar:end{t}"), [s, 0.0, 0.0], [s * a, 0.0, 0.0]);
                plane(&mut faces, Piece::Drawer, &format!("bar:gap{t}"), [-s, 0.0, 0.0], [s * (a - BAR_T), 0.0, 0.0]);
            }
            plane(&mut faces, Piece::Drawer, "bar:outer", [0.0, -1.0, 0.0], [0.0, fy - out, 0.0]);
            plane(&mut faces, Piece::Drawer, "bar:inner", [0.0, 1.0, 0.0], [0.0, fy - n("pullClear"), 0.0]);
            plan
        };
        let root = pn("root");
        let trim = along_x(
            &[[fy + 0.5, root - 0.5], [fy + 0.5, top + 1.0], [fy - out - 2.0, top + 1.0], [fy - out - 2.0, root + out + 2.0]],
            -a - 2.0,
            a + 2.0,
        );
        dr = dr.add(&plan.intersect(&trim));
        plane(&mut faces, Piece::Drawer, "pull:under", [0.0, -C, -C], [0.0, fy, root]);
        plane(&mut faces, Piece::Drawer, "pull:top", [0.0, 0.0, 1.0], [0.0, 0.0, top]);
    } else if pull == "cup" {
        let (rr, dd) = (n("cupW") / 2.0, n("cupDepth"));
        let root = pn("root");
        let half = along_y(&arc(0.0, root, rr, P, 2.0 * P, 2 * q), fy - e, fy + dd);
        let trim = along_x(
            &[[fy - e, root - rr - 1.0], [fy + dd, root - rr - 1.0], [fy + dd, root - dd], [fy - e, root + e]],
            -rr - 1.0,
            rr + 1.0,
        );
        dr = dr.subtract(&half.intersect(&trim));
        cyl(&mut faces, Piece::Drawer, "cup:round", [0.0, 0.0, root], [0.0, 1.0, 0.0], rr);
        plane(&mut faces, Piece::Drawer, "cup:back", [0.0, -1.0, 0.0], [0.0, fy + dd, 0.0]);
        plane(&mut faces, Piece::Drawer, "cup:roof", [0.0, -C, -C], [0.0, fy, root]);
    } else if pull == "notch" {
        let w2 = n("notchW") / 2.0;
        let low = fz1 - n("notchD");
        let rn = js::min(n("notchD"), w2);
        let mut pts: Vec<P2> = vec![[w2, fz1 + e], [-w2, fz1 + e]];
        for (cx, a0) in [(-w2 + rn, P), (w2 - rn, 1.5 * P)] {
            for pt in arc(cx, low + rn, rn, a0, a0 + P / 2.0, q) {
                let last = pts[pts.len() - 1];
                if js::hypot2(pt[0] - last[0], pt[1] - last[1]) > 1e-9 {
                    pts.push(pt);
                }
            }
        }
        dr = dr.subtract(&along_y(&pts, fy0 - e, ty0 + wt + e));
        for s in [-1.0, 1.0] {
            let t = if s < 0.0 { 0 } else { 1 };
            plane(&mut faces, Piece::Drawer, &format!("notch:side{t}"), [-s, 0.0, 0.0], [s * w2, 0.0, 0.0]);
            cyl(&mut faces, Piece::Drawer, &format!("notch:corner{t}"), [s * (w2 - rn), 0.0, low + rn], [0.0, 1.0, 0.0], rn);
        }
        plane(&mut faces, Piece::Drawer, "notch:floor", [0.0, 0.0, 1.0], [0.0, 0.0, low]);
    }

    // lay the pieces out
    let pull_out = match &p {
        Some(v) if jv::n(v, "out") > 0.0 => jv::n(v, "out"),
        _ => 0.0,
    };
    let (dy0, dy1) = (fy0 - pull_out, ty1);
    let ym = (dy0 + dy1) / 2.0;
    let dw = 2.0 * js::max(fx, if p.is_some() { pn("half") } else { 0.0 });
    let show = jv::s(f, "dbShow");
    let (mut shift_box, mut shift_drawer) = (0.0, 0.0);
    if show == "both" {
        let total = w + n("gap") + dw;
        shift_box = -total / 2.0 + w / 2.0;
        shift_drawer = total / 2.0 - dw / 2.0;
    }
    let mut pieces: Vec<Manifold> = Vec::new();
    let mut items: Vec<(Piece, How, f64)> = Vec::new();
    if show != "drawer" {
        if show == "inplace" {
            pieces.push(bxm.clone());
            items.push((Piece::Box, How::Place, shift_box));
        } else {
            pieces.push(bxm.rotate(-90.0, 0.0, 0.0).translate([0.0, -h / 2.0, d / 2.0]).translate([shift_box, 0.0, 0.0]));
            items.push((Piece::Box, How::Print(Piece::Box), shift_box));
        }
    }
    if show != "box" {
        if show == "inplace" {
            pieces.push(dr.clone());
            items.push((Piece::Drawer, How::Place, shift_drawer));
        } else {
            pieces.push(dr.translate([shift_drawer, -ym, -tz0]));
            items.push((Piece::Drawer, How::Print(Piece::Drawer), shift_drawer));
        }
    }
    let m = if pieces.len() == 1 { pieces.remove(0) } else { Manifold::union(&pieces) };
    let info = json!({"boxVolume": jv::num(bxm.volume()), "drawerVolume": jv::num(dr.volume()), "overlap": jv::num(bxm.intersect(&dr).volume()),
        "travel": stop.map_or(Value::Null, |s| jv::num(s[4]))});
    let drawer_at = if show == "box" {
        None
    } else if show == "inplace" {
        Some([0.0, 0.0, 0.0])
    } else {
        Some([shift_drawer, -ym, -tz0])
    };
    Drawer { m, info, drawer_at, parts: (bxm, dr), faces, items, h, d, ym, tray_z0: tz0, id: js::string_of(f.get("id")) }
}
