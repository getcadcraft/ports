//! slotpeg-mesh.js (0.17.0): the Slot peg's solid and its named faces (the sizes and rules are in `slotpeg`). Built lying as it prints: X = a (through the
//! board), Y = s (up the slot), Z = across the slot with the lowest point at 0. Added to a face it is turned so that X runs out of the face.

use crate::hw_lib::{Lib, P2, extrude};
use crate::js;
use crate::jv;
use crate::slotpeg::{LAND, SlotPegGeom, slot_peg_geometry};
use crate::vec::{V3, norm};
use cc_manifold::{CrossSection, Manifold};
use serde_json::{Value, json};

/// A named face of the peg before it is placed: a plane (normal, point) or a cylinder (axis point, direction, radius).
enum Face {
    Plane(V3, V3),
    Cyl(V3, V3, f64),
}

/// What `slotPegSolid` returns: the solid, its sizes, the lowest point `zc`, and the faces it declared.
pub struct Peg {
    pub m: Manifold,
    pub k: SlotPegGeom,
    pub zc: f64,
    id: String,
    add: bool,
    faces_list: Vec<Face>,
}

impl Peg {
    /// `faces(at, dir)`: the named flat and round faces, as tool surfaces; `at` puts a point of the lying piece in the part, `dir` a direction.
    pub fn faces(&self, at: &dyn Fn(V3) -> V3, dir: &dyn Fn(V3) -> V3) -> Vec<Value> {
        let to_frame = |p: V3| if self.add { [self.zc - p[2], p[1], p[0]] } else { p };
        let turn_dir = |d: V3| if self.add { [-d[2], d[1], d[0]] } else { d };
        let name = |s: String| format!("{}.{s}", self.id);
        let mut planes = 0;
        let mut cyls = 0;
        let mut out = Vec::new();
        for f in &self.faces_list {
            match f {
                Face::Plane(n, o) => {
                    out.push(json!({"name": name(format!("flat:{planes}")), "type": "plane", "n": norm(dir(turn_dir(*n))), "o": at(to_frame(*o))}));
                    planes += 1;
                }
                Face::Cyl(o, d, r) => {
                    out.push(json!({"name": name(format!("round:{cyls}")), "type": "cylinder", "axis": {"o": at(to_frame(*o)), "d": norm(dir(turn_dir(*d)))}, "r": jv::num(*r)}));
                    cyls += 1;
                }
            }
        }
        out
    }
}

/// `slotPegSolid(f, lib)`.
pub fn slot_peg_solid(f: &Value, lib: &Lib) -> Result<Peg, String> {
    let res = lib.res as f64;
    let k = slot_peg_geometry(f);
    let add = jv::s(f, "op") == "add";
    let (rb, sc, hs, lw, out, tip, run, stem, flange, catch_at, bar, body_end, length) =
        (k.rb, k.sc, k.hs, k.lw, k.out, k.tip, k.run, k.stem, k.flange, k.catch_at, k.bar, k.body_end, k.length);
    let n = |key: &str| jv::n(f, key);
    let h = lw / 2.0 - 0.02;
    let two = n("legs") == 2.0;
    let (leg_l, leg_t) = (n("legL"), n("legT"));
    let half = n("slotH") / 2.0 + n("margin");
    let wall = n("slotW") / 2.0 + n("margin");
    let flat = add || jv::truthy(f.get("flatSide"));
    let front = jv::s(f, "front");
    let lowest = if add || flat {
        rb
    } else {
        js::max(
            wall,
            if front == "peg" {
                n("lipD") / 2.0
            } else if front == "hook" {
                n("width") / 2.0
            } else {
                0.0
            },
        )
    };
    let zc = lowest;
    let e = lib.e;
    let mut planes: Vec<Face> = Vec::new();
    let mut cyls: Vec<Face> = Vec::new();
    // faces are listed planes first, then cylinders, as the JS lists them
    let ccw = |pts: &[P2]| -> CrossSection {
        let mut area = 0.0;
        for i in 0..pts.len() {
            let [a, b] = pts[i];
            let [c, d] = pts[(i + 1) % pts.len()];
            area += a * d - c * b;
        }
        let loop_: Vec<P2> = if area < 0.0 { pts.iter().rev().copied().collect() } else { pts.to_vec() };
        lib.poly(&[loop_])
    };
    let plane = |planes: &mut Vec<Face>, nn: V3, o: V3| planes.push(Face::Plane(nn, o));
    let px = |planes: &mut Vec<Face>, x: f64| plane(planes, [1.0, 0.0, 0.0], [x, 0.0, zc]);
    let py = |planes: &mut Vec<Face>, y: f64| plane(planes, [0.0, 1.0, 0.0], [0.0, y, zc]);
    let pz = |planes: &mut Vec<Face>, z: f64| plane(planes, [0.0, 0.0, 1.0], [0.0, 0.0, z]);
    let bx = |planes: &mut Vec<Face>, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64| -> Manifold {
        px(planes, x0);
        px(planes, x1);
        py(planes, y0);
        py(planes, y1);
        pz(planes, z0);
        pz(planes, z1);
        Manifold::cube([x1 - x0, y1 - y0, z1 - z0], false).translate([x0, y0, z0])
    };
    let nn = js::max(4.0, (res / 2.0).ceil()) as usize;
    let pi = std::f64::consts::PI;
    let mut ring: Vec<P2> = Vec::new();
    for i in 0..=nn {
        let a = -pi / 2.0 + pi * i as f64 / nn as f64;
        ring.push([sc + rb * js::cos(a), zc + rb * js::sin(a)]);
    }
    for i in 0..=nn {
        let a = pi / 2.0 + pi * i as f64 / nn as f64;
        ring.push([-sc + rb * js::cos(a), zc + rb * js::sin(a)]);
    }
    if sc == 0.0 {
        if nn + 1 < ring.len() {
            ring.remove(nn + 1);
        }
        ring.pop();
    }
    let whole = ccw(&ring);
    let side = |planes: &mut Vec<Face>, x0: f64, x1: f64, s0: f64, s1: f64| -> CrossSection {
        px(planes, x0);
        px(planes, x1);
        for s in [s0, s1] {
            if js::abs(s) < hs - 1e-9 {
                py(planes, s);
            }
        }
        ccw(&[[x0, s0], [x1, s0], [x1, s1], [x0, s1]])
    };
    let slot_shaped = |rects: &[CrossSection], x0: f64, x1: f64| -> Result<Manifold, String> {
        let mut it = rects.iter();
        let first = it.next().ok_or_else(|| "slotpeg: no side view".to_string())?;
        let plan = it.fold(first.clone(), |a, b| a.add(b));
        let tall = extrude(&plan, 2.0 * rb + 2.0).translate([0.0, 0.0, zc - rb - 1.0]);
        Ok(tall.intersect(&lib.along(&whole, x1 - x0).translate([(x0 + x1) / 2.0, 0.0, 0.0])))
    };
    let ys: Vec<f64> = if sc > 0.0 { vec![sc, -sc] } else { vec![0.0] };
    for y in ys {
        cyls.push(Face::Cyl([0.0, y, zc], [1.0, 0.0, 0.0], rb));
    }
    pz(&mut planes, zc - rb);
    pz(&mut planes, zc + rb);
    // the catch (side +1 = top, -1 = bottom)
    let catch_ = |planes: &mut Vec<Face>, side: f64, inner: f64| -> Manifold {
        let y = |s: f64| side * s;
        let (x0, x1) = (catch_at, catch_at + LAND);
        let x2 = x1 + run;
        let prof: [P2; 5] = [[x0, y(inner)], [x0, y(tip)], [x1, y(tip)], [x2, y(out)], [x2, y(inner)]];
        let a = extrude(&ccw(&prof), 2.0 * h).translate([0.0, 0.0, zc - h]);
        let low = zc - h + (tip - out);
        let sec: [P2; 5] = [[y(inner), zc - h], [y(out), zc - h], [y(tip), low], [y(tip), zc + h], [y(inner), zc + h]];
        let b = lib.along(&ccw(&sec), x2 - x0 + 2.0).translate([(x0 + x2) / 2.0, 0.0, 0.0]);
        px(planes, x0);
        px(planes, x2);
        py(planes, y(tip));
        py(planes, y(out));
        py(planes, y(inner));
        pz(planes, zc - h);
        pz(planes, zc + h);
        plane(planes, [tip - out, side * run, 0.0], [x1, y(tip), zc]);
        plane(planes, [0.0, side, -1.0], [x0, y(out), zc - h]);
        a.intersect(&b)
    };
    let mut list: Vec<Manifold> = Vec::new();
    if !add {
        list.push(bx(&mut planes, 0.0, flange, -half, half, if flat { zc - rb } else { zc - wall }, zc + wall));
    }
    let x0 = if add { -e } else { flange - e };
    let (bar_end, leg_end) = (length, catch_at + leg_l);
    let mut rects = vec![
        side(&mut planes, x0, body_end, -(n("slotH") / 2.0), n("slotH") / 2.0),
        side(&mut planes, body_end - e, leg_end + bar / 2.0, -stem, stem),
        side(&mut planes, leg_end, bar_end, if two { -out } else { -stem }, out),
    ];
    let sides: Vec<f64> = if two { vec![1.0, -1.0] } else { vec![1.0] };
    for &s in &sides {
        let (a, b) = if s > 0.0 { (out - leg_t, out) } else { (-out, -(out - leg_t)) };
        rects.push(side(&mut planes, catch_at, leg_end + bar / 2.0, a, b));
    }
    list.push(slot_shaped(&rects, x0, bar_end)?);
    for &s in &sides {
        list.push(catch_(&mut planes, s, out - 0.05));
    }
    if !two {
        list.push(catch_(&mut planes, -1.0, stem - e));
    }
    // the front piece, in front of x = 0
    if !add && front == "peg" {
        let th = n("pegTilt") * pi / 180.0;
        let d = [-js::cos(th), js::sin(th), 0.0];
        let o = [flange / 2.0, 0.0, zc];
        let reach = flange / 2.0 / js::cos(th) + n("pegLen");
        let post = |r: f64, t0: f64, len: f64| -> Manifold {
            let c = Manifold::cylinder(len, r, r, lib.res as i32, false).translate([0.0, 0.0, t0]);
            c.rotate(0.0, 90.0, 0.0).rotate(0.0, 0.0, 180.0 - n("pegTilt")).translate(o)
        };
        let at = |t: f64| [o[0] + d[0] * t, o[1] + d[1] * t, zc];
        let mut peg = lib.union(vec![post(n("pegD") / 2.0, 0.0, reach + e), post(n("lipD") / 2.0, reach, n("lipT"))]);
        if flat {
            peg = peg.trim_by_plane([0.0, 0.0, 1.0], zc - rb);
            pz(&mut planes, zc - rb);
        }
        list.push(peg);
        cyls.push(Face::Cyl(o, d, n("pegD") / 2.0));
        cyls.push(Face::Cyl(o, d, n("lipD") / 2.0));
        for t in [0.0, reach, reach + n("lipT"), reach + e] {
            plane(&mut planes, d, at(t));
        }
    } else if !add && front == "hook" {
        let (arm, width) = (n("arm"), n("width"));
        let x0 = -n("reach") - arm;
        let y0 = -arm / 2.0;
        let z0 = if flat { js::max(zc - width / 2.0, zc - rb) } else { zc - width / 2.0 };
        let z1 = zc + width / 2.0;
        list.push(bx(&mut planes, x0, flange / 2.0, y0, y0 + arm, z0, z1));
        list.push(bx(&mut planes, x0, x0 + arm, y0 + arm - e, y0 + arm + n("tipH"), z0, z1));
    }
    let m = lib.union(list);
    let placed = if add { m.rotate(0.0, -90.0, 0.0).translate([zc, 0.0, 0.0]) } else { m };
    planes.extend(cyls);
    Ok(Peg { m: placed, k, zc, id: js::string_of(f.get("id")), add, faces_list: planes })
}
