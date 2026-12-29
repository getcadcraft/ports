//! tray-mesh.js (0.17.0): the mesh kernel's Insert tray (fields and words: `tray`). The cavity is read from a box step's own sizes, or from the body under a
//! picked rim face; the tray (floor plate, walls, dividers, finger notches) is built in the cavity's own axes, then laid beside the body on its print plane,
//! or (Show in place) stood inside the box.
//!
//! Under a rim face the outline is the free space that stays free all the way down: the rim's inner loop less the shadow of everything of the body between
//! the floor and the rim, so a tray passes every narrowing on its way in. The shadow is `project_up`: this tree's kernel has no `Manifold.project`, so the
//! shadow is the union of the triangles that face up, seen from above.

use crate::boxlid_mesh::{face_ring, rrect};
use crate::boxlid_parts::{divider_rects, screw_dims, slide_facts};
use crate::drawerbox::drawer_geometry;
use crate::drawerbox_mesh::drawer_solid;
use crate::hardware::openbox_geometry;
use crate::hw_lib::{Lib, extrude};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{Ctx, FR, Out, Tool, body_faces, resolve_plane};
use crate::seatpad_mesh::Say;
use crate::sheet_convert_mesh::find_face;
use crate::tray::is_tray_source;
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule, JoinType, Manifold, OpType, Status};
use serde_json::{Value, json};
use std::rc::Rc;

const E: f64 = 1e-3;
/// mm between the tray's top and the underside of a lid's plug.
pub const LID_ROOM: f64 = 0.2;
/// mm a tray shown in place stands off the floor, so the two stay separate pieces.
pub const SHOW_LIFT: f64 = 0.05;
/// mm the floor under the tray may rise or fall.
pub const FLOOR_FLAT: f64 = 0.2;

type P2 = [f64; 2];

fn area(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}
fn inside(p: &[P2], [x, y]: P2) -> bool {
    let mut c = false;
    let mut j = p.len().wrapping_sub(1);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[j]);
        if (a[1] > y) != (b[1] > y) && x < a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) {
            c = !c;
        }
        j = i;
    }
    c
}
fn nearest(p: &[P2], [x, y]: P2) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx * dx + dy * dy;
        let k = if l != 0.0 { js::max(0.0, js::min(1.0, ((x - a[0]) * dx + (y - a[1]) * dy) / l)) } else { 0.0 };
        best = js::min(best, js::hypot2(a[0] + k * dx - x, a[1] + k * dy - y));
    }
    best
}
/// Where the line of constant second axis `at` lies inside the loops: `[[from, to], ...]`. `swap` = read the loops as (y, x).
fn spans(loops: &[Vec<P2>], at: f64, swap: bool) -> Vec<[f64; 2]> {
    let mut xs: Vec<f64> = Vec::new();
    for p in loops {
        for i in 0..p.len() {
            let q = p[(i + 1) % p.len()];
            let (a, b) = if swap { ([p[i][1], p[i][0]], [q[1], q[0]]) } else { (p[i], q) };
            if (a[1] > at) != (b[1] > at) {
                xs.push(a[0] + (b[0] - a[0]) * (at - a[1]) / (b[1] - a[1]));
            }
        }
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    xs.chunks(2).filter(|c| c.len() == 2).map(|c| [c[0], c[1]]).collect()
}
fn widest(list: &[[f64; 2]]) -> Option<[f64; 2]> {
    list.iter().fold(None, |a: Option<[f64; 2]>, s| match a {
        Some(b) if !(s[1] - s[0] > b[1] - b[0]) => Some(b),
        _ => Some(*s),
    })
}
/// A point inside a simple loop: its centroid when that is inside, else the middle of the widest stretch at the centroid's height.
fn point_in(p: &[P2]) -> P2 {
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for i in 0..p.len() {
        let (u, w) = (p[i], p[(i + 1) % p.len()]);
        let k = u[0] * w[1] - w[0] * u[1];
        a += k;
        cx += (u[0] + w[0]) * k;
        cy += (u[1] + w[1]) * k;
    }
    let c = [cx / (3.0 * a), cy / (3.0 * a)];
    if inside(p, c) {
        return c;
    }
    match widest(&spans(&[p.to_vec()], c[1] + 1e-6, false)) {
        Some(s) => [(s[0] + s[1]) / 2.0, c[1]],
        None => p[0],
    }
}

/// The shadow of a solid seen from above: the union of the triangles that face up.
fn project_up(m: &Manifold) -> CrossSection {
    let g = m.get_mesh();
    let np = g.num_prop as usize;
    let pt = |i: u32| -> P2 { [f64::from(g.vert_properties[i as usize * np]), f64::from(g.vert_properties[i as usize * np + 1])] };
    let mut tris: Vec<CrossSection> = Vec::new();
    for c in g.tri_verts.chunks(3) {
        if let [a, b, d] = c {
            let (p, q, r) = (pt(*a), pt(*b), pt(*d));
            let ar = (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
            if ar > 0.0 {
                tris.push(CrossSection::new(&[vec![p, q, r]], FillRule::Positive));
            }
        }
    }
    CrossSection::batch_boolean(&tris, OpType::Add)
}

fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn fnum(x: f64) -> F {
    F::N(x)
}
fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| a.get(i).and_then(|y| jv::as_num(Some(y))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// `trayTools(f, ctx, lib)`, the messages worded by the catalog.
pub fn tray_tools(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    tray_tools_with(f, ctx, &t)
}

/// `trayTools` with the wording of messages given (the oracle runs the JS with no catalog).
pub fn tray_tools_with(f: &Value, ctx: &mut Ctx, say: Say) -> FR<Out> {
    let res = js::max(8.0, js::min(720.0, js::round(ctx.resolution_or64())));
    let lib = Lib::new(res);
    let quarter = js::max(4.0, js::round(res / 4.0));
    let n = |k: &str| jv::n(f, k);
    let cs = |loops: &[Vec<P2>]| CrossSection::new(loops, FillRule::Positive);
    let off = |c: &CrossSection, d: f64| c.offset(d, JoinType::Miter, 2.0, res as i32);
    let up = |c: &CrossSection, h: f64, z: f64| extrude(c, h).translate([0.0, 0.0, z]);
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| cs(&[vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]);
    let fail = |key: &str, vals: &[(&str, F)]| -> String { say(key, vals) };

    // the cavity: region (2D, in its own axes), origin (world, on the floor), axes, depth up to the rim, the lid's reach
    let c = n("clearance");
    let mut zone = 0.0;
    let mut source: Option<Value> = None;
    let mut standing = true;
    let (ex, ey, ez, floor_at, depth, region, outline, lay): (V3, V3, V3, V3, f64, CrossSection, CrossSection, (V3, V3, V3, V3));
    let mut level = 0.0;
    if jv::s(f, "trFor") != "rim" {
        let feats = jv::arr(ctx.part.get("features"));
        let at = feats.iter().position(|g| jv::s(g, "id") == jv::s(f, "trFor"));
        let mine = feats.iter().position(|g| jv::s(g, "id") == jv::s(f, "id"));
        let Some(src) = at.map(|i| feats[i].clone()) else { return Err(fail("hardware.err.tray_gone", &[])) };
        let name = F::S(js::str_of(src.get("name")));
        if !is_tray_source(Some(&src)) {
            return Err(fail("hardware.err.tray_source", &[("name", name)]));
        }
        if mine.is_some_and(|m| at.is_some_and(|a| a > m)) {
            return Err(fail("hardware.err.tray_later", &[("name", name)]));
        }
        if !ctx.results.get(&jv::s(&src, "id").to_string()).is_some_and(|r| jv::is_str(r.get("status"), "ok")) {
            return Err(fail("hardware.err.tray_broken", &[("name", name)]));
        }
        let frame = resolve_plane(src.get("plane").unwrap_or(&Value::Null), ctx)?;
        let a = (jv::as_num(src.get("angle")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0)) * std::f64::consts::PI / 180.0;
        let exv = v::add(v::mul(frame.x, js::cos(a)), v::mul(frame.y, js::sin(a)));
        let eyv = v::add(v::mul(frame.x, -js::sin(a)), v::mul(frame.y, js::cos(a)));
        let ezv = frame.n;
        let sat = jv::arr(src.get("at"));
        let (sx, sy) = (jv::as_num(sat.first()).unwrap_or(f64::NAN), jv::as_num(sat.get(1)).unwrap_or(f64::NAN));
        let base = v::add(frame.o, v::add(v::mul(frame.x, sx), v::mul(frame.y, sy)));
        let (mut ox, mut oy, mut oz) = (0.0, 0.0, 0.0);
        let sn = |k: &str| jv::n(&src, k);
        let lp: Vec<P2>;
        let d: f64;
        if jv::s(&src, "type") == "boxlid" {
            lp = rrect(
                sn("length") - 2.0 * sn("wall"),
                sn("width") - 2.0 * sn("wall"),
                js::max(sn("radius") - sn("wall"), 0.0),
                quarter,
                0.0,
                0.0,
            );
            oz = sn("floor");
            d = sn("height") - sn("floor");
            let style = jv::s(&src, "style");
            if style == "plug" || style == "both" {
                zone = sn("depth");
            } else if style == "slide" {
                zone = sn("height") - jv::n(&slide_facts(&src), "sill");
            } else if style == "screw" {
                zone = match screw_dims(&src, (sn("length") - 2.0 * sn("wall")) / 2.0, sn("wall"), false) {
                    Ok(z) => Some(jv::n(&z, "zone")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0),
                    Err(_) => 0.0,
                };
            }
        } else if jv::s(&src, "kind") == "openbox" {
            let g = openbox_geometry(&src);
            if !(sn("bottom") > 0.0) {
                return Err(fail("hardware.err.tray_floorless", &[("name", name)]));
            }
            if jv::s(&src, "boxShape") == "round" {
                let r = sn("boxD") / 2.0 - sn("wall");
                lp = (0..res as usize)
                    .map(|i| {
                        [r * js::cos(2.0 * std::f64::consts::PI * i as f64 / res), r * js::sin(2.0 * std::f64::consts::PI * i as f64 / res)]
                    })
                    .collect();
            } else {
                lp = rrect(jv::n(&g, "inLength"), jv::n(&g, "inWidth"), jv::n(&g, "inner"), quarter, 0.0, 0.0);
            }
            oz = sn("bottom");
            d = jv::n(&g, "inHeight");
            standing = !jv::truthy(src.get("reverse"));
        } else {
            let g = drawer_geometry(&src);
            let w = sn("drWall");
            let (y0, y1) = (g.tray[3] + w, g.tray[4] - w);
            lp = rrect(2.0 * (g.tray[0] - w), y1 - y0, 0.0, 1.0, 0.0, 0.0);
            d = g.tray[2] - (g.tray[1] + sn("drFloor"));
            let where_ = drawer_solid(&src, &lib).drawer_at;
            standing = where_.is_some() && !jv::truthy(src.get("reverse"));
            let dd = where_.unwrap_or([0.0, 0.0, 0.0]);
            ox = dd[0];
            oy = (y0 + y1) / 2.0 + dd[1];
            oz = g.tray[1] + sn("drFloor") + dd[2];
        }
        let reg = cs(&[lp]);
        floor_at = v::add(base, v::add(v::mul(exv, ox), v::add(v::mul(eyv, oy), v::mul(ezv, oz))));
        if n("trRest") > 0.0 {
            return Err(fail("hardware.err.tray_no_ledge", &[("z", fnum(r6(n("trRest"))))]));
        }
        outline = reg.clone();
        region = reg;
        lay = (frame.x, frame.y, frame.n, base);
        (ex, ey, ez, depth) = (exv, eyv, ezv, d);
        source = Some(src);
    } else {
        let Some(body) = ctx.body.clone() else { return Err(fail("hardware.err.tray_no_body", &[])) };
        let Some(b) = body_faces(ctx) else { return Err(fail("hardware.err.tray_no_body", &[])) };
        let fi = if jv::truthy(f.get("trRim")) { f.get("trRim").and_then(|r| find_face(&b.named.faces, r)) } else { None };
        let Some(fi) = fi else { return Err(fail("hardware.err.tray_rim_gone", &[])) };
        if b.named.faces[fi].ty != "plane" {
            return Err(fail("hardware.err.tray_rim_flat", &[]));
        }
        let Some(ring) = face_ring(&b.mesh, &b.named, fi) else { return Err(fail("hardware.err.tray_rim_flat", &[])) };
        let nrm = v::norm(ring.n);
        let ground = v::base_plane("top").ok_or_else(|| "no top plane".to_string())?;
        let mut ax = v::sub(ground.x, v::mul(nrm, v::dot(ground.x, nrm)));
        if v::len(ax) < 0.5 {
            ax = v::sub(ground.y, v::mul(nrm, v::dot(ground.y, nrm)));
        }
        let exv = v::norm(ax);
        let eyv = v::cross(nrm, exv);
        let o = ring.o;
        let to2 = |p: V3| -> P2 {
            let dd = v::sub(p, o);
            [v::dot(dd, exv), v::dot(dd, eyv)]
        };
        let loops: Vec<Vec<P2>> = ring
            .loops
            .iter()
            .map(|l| l.iter().map(|[u, w]| to2(v::add(o, v::add(v::mul(ring.x, *u), v::mul(ring.y, *w))))).collect())
            .collect();
        let nest: Vec<usize> =
            loops.iter().enumerate().map(|(i, l)| loops.iter().enumerate().filter(|(j, m)| *j != i && inside(m, l[0])).count()).collect();
        let holes: Vec<usize> = (0..loops.len()).filter(|i| nest[*i] % 2 == 1).collect();
        if holes.is_empty() {
            return Err(fail("hardware.err.tray_not_hollow", &[]));
        }
        let hit: Option<P2> = f.get("trRimAt").filter(|x| jv::truthy(Some(x))).map(|x| to2(p3(Some(x))));
        let mut pick = holes[0];
        if let Some(h) = hit {
            pick = match holes.iter().copied().find(|i| inside(&loops[*i], h)) {
                Some(i) => i,
                None => holes.iter().copied().fold(holes[0], |a, i| if nearest(&loops[i], h) < nearest(&loops[a], h) { i } else { a }),
            };
        }
        if loops.iter().enumerate().any(|(i, l)| i != pick && nest[i] > nest[pick] && inside(&loops[pick], l[0])) {
            return Err(fail("hardware.err.tray_islands", &[]));
        }
        let rim: Vec<P2> = if area(&loops[pick]) < 0.0 { loops[pick].iter().rev().copied().collect() } else { loops[pick].clone() };
        // the body in the cavity's axes, the rim at height 0
        let local = body.transform_mat4(&v::basis_matrix(
            [exv[0], eyv[0], nrm[0]],
            [exv[1], eyv[1], nrm[1]],
            [exv[2], eyv[2], nrm[2]],
            [-v::dot(exv, o), -v::dot(eyv, o), -v::dot(nrm, o)],
        ));
        let mesh = local.get_mesh();
        let np = mesh.num_prop as usize;
        let pv = |i: usize, k: usize| f64::from(mesh.vert_properties[i * np + k]);
        let down = |px: f64, py: f64| -> f64 {
            let mut z0 = f64::NEG_INFINITY;
            for tr in mesh.tri_verts.chunks(3) {
                let (a, bk, cc) = (tr[0] as usize, tr[1] as usize, tr[2] as usize);
                let d = (pv(bk, 1) - pv(cc, 1)) * (pv(a, 0) - pv(cc, 0)) + (pv(cc, 0) - pv(bk, 0)) * (pv(a, 1) - pv(cc, 1));
                if js::abs(d) < 1e-12 {
                    continue;
                }
                let u = ((pv(bk, 1) - pv(cc, 1)) * (px - pv(cc, 0)) + (pv(cc, 0) - pv(bk, 0)) * (py - pv(cc, 1))) / d;
                let w = ((pv(cc, 1) - pv(a, 1)) * (px - pv(cc, 0)) + (pv(a, 0) - pv(cc, 0)) * (py - pv(cc, 1))) / d;
                if u < -1e-9 || w < -1e-9 || u + w > 1.0 + 1e-9 {
                    continue;
                }
                let z = u * pv(a, 2) + w * pv(bk, 2) + (1.0 - u - w) * pv(cc, 2);
                if z < -0.01 && z > z0 {
                    z0 = z;
                }
            }
            z0
        };
        let centre = point_in(&rim);
        let xs: Vec<f64> = rim.iter().map(|p| p[0]).collect();
        let ys: Vec<f64> = rim.iter().map(|p| p[1]).collect();
        let (xmin, xmax) = (xs.iter().copied().fold(f64::INFINITY, f64::min), xs.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let (ymin, ymax) = (ys.iter().copied().fold(f64::INFINITY, f64::min), ys.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let mut probes: Vec<P2> = vec![centre, centre];
        for i in 1..6 {
            for j in 1..6 {
                let p = [xmin + (xmax - xmin) * i as f64 / 6.0 + 0.0137, ymin + (ymax - ymin) * j as f64 / 6.0 + 0.0071];
                if inside(&rim, p) {
                    probes.push(p);
                }
            }
        }
        let mut levels: Vec<(f64, usize)> = Vec::new();
        for [px, py] in probes {
            let z = down(px, py);
            if z > f64::NEG_INFINITY {
                let k = js::round(z * 1e3) / 1e3;
                match levels.iter_mut().find(|(a, _)| *a == k) {
                    Some(l) => l.1 += 1,
                    None => levels.push((k, 1)),
                }
            }
        }
        levels.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal)));
        let mut zf = levels.first().map_or(f64::NEG_INFINITY, |l| l.0);
        if !(zf <= -1.0) {
            return Err(fail("hardware.err.tray_not_hollow", &[]));
        }
        zf = js::round(zf * 1e4) / 1e4;
        let dep = -zf;
        level = zf + n("trRest");
        floor_at = v::add(o, v::mul(nrm, zf));
        let hole = cs(&[rim]);
        let free = |from: f64| -> CrossSection {
            let prism = up(&off(&hole, -0.002), -from - 0.002, from);
            let in_way = local.intersect(&prism);
            let left = if in_way.is_empty() {
                hole.clone()
            } else {
                hole.subtract(&off(&off(&cs(&project_up(&in_way).to_polygons()), -0.01), 0.01))
            };
            off(&off(&left, -0.01), 0.01)
        };
        if !(level + FLOOR_FLAT < -1.0) {
            return Err(fail("hardware.err.tray_shallow", &[("max", fnum(r6(js::max(0.0, dep - n("trRest")))))]));
        }
        let open = free(level + FLOOR_FLAT);
        let polys: Vec<Vec<P2>> = open.to_polygons().into_iter().filter(|p| js::abs(area(p)) > 0.05).collect();
        let mut outers: Vec<&Vec<P2>> = polys.iter().filter(|p| area(p) > 0.0).collect();
        outers.sort_by(|a, b| (area(b) - area(a)).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
        if outers.is_empty() {
            return Err(fail("hardware.err.tray_no_room", &[]));
        }
        if polys.iter().any(|p| area(p) < 0.0 && area(p) < -0.5) {
            return Err(fail("hardware.err.tray_islands", &[]));
        }
        if outers.len() > 1 && area(outers[1]) > 0.01 * area(outers[0]) {
            return Err(fail("hardware.err.tray_split", &[]));
        }
        let reg = cs(&[outers[0].clone()]);
        let under = off(&reg, -c);
        if !under.is_empty() {
            let below = local.slice(level - FLOOR_FLAT - 0.001);
            if n("trRest") > 0.0 {
                let carried = under.intersect(&below);
                let (bmin, bmax) = under.bounds();
                let mid = [(bmin[0] + bmax[0]) / 2.0, (bmin[1] + bmax[1]) / 2.0];
                let hull = if carried.is_empty() { None } else { Some(CrossSection::hull(&[carried.clone()]).to_polygons()) };
                let gap_top = under.subtract(&local.slice(level + 0.01)).area();
                let ok = carried.area() >= 1.0 && hull.is_some_and(|h| h.iter().any(|p| inside(p, mid))) && gap_top > 0.5 * under.area();
                if !ok {
                    return Err(fail("hardware.err.tray_no_ledge", &[("z", fnum(r6(n("trRest"))))]));
                }
            } else if under.subtract(&below).area() > 0.5 {
                return Err(fail("hardware.err.tray_floor", &[]));
            }
        }
        // beside the body, standing on its lowest level
        let (bmin, bmax) = body.bounding_box();
        let (mut low, mut at0) = (f64::INFINITY, [0.0; 3]);
        for i in 0..8usize {
            let p: V3 = std::array::from_fn(|k| if (i >> k) & 1 == 1 { bmax[k] } else { bmin[k] });
            low = js::min(low, v::dot(p, ground.n));
            at0 = v::add(at0, v::mul(p, 1.0 / 8.0));
        }
        lay = (ground.x, ground.y, ground.n, v::add(at0, v::mul(ground.n, low - v::dot(at0, ground.n))));
        outline = reg.clone();
        region = reg;
        (ex, ey, ez, depth) = (exv, eyv, nrm, dep);
    }

    // the wall height
    let rest = n("trRest");
    let avail = depth - rest - zone - if zone > 0.0 { LID_ROOM } else { 0.0 };
    let floor = n("trFloor");
    if !(avail >= floor + 1.0) {
        return Err(fail("hardware.err.tray_shallow", &[("max", fnum(r6(js::max(0.0, avail))))]));
    }
    let hh = if n("trHigh") > 0.0 { n("trHigh") } else { avail };
    if hh > avail + 1e-9 {
        let key = if zone > 0.0 { "hardware.err.tray_under_lid" } else { "hardware.err.tray_above_rim" };
        return Err(fail(key, &[("max", fnum(r6(avail))), ("z", fnum(r6(zone)))]));
    }
    if hh < floor + 0.5 {
        return Err(fail("hardware.err.tray_shallow", &[("max", fnum(r6(avail)))]));
    }

    // the tray, its underside at 0
    let out = off(&outline, -c);
    if out.is_empty() {
        return Err(fail("hardware.err.tray_no_room", &[]));
    }
    let pieces = out.to_polygons().into_iter().filter(|p| area(p) > 0.05).count();
    if pieces != 1 {
        return Err(fail("hardware.err.tray_no_room", &[]));
    }
    let (b2min, b2max) = out.bounds();
    let (w, d) = (b2max[0] - b2min[0], b2max[1] - b2min[1]);
    let mid = [(b2min[0] + b2max[0]) / 2.0, (b2min[1] + b2max[1]) / 2.0];
    let wall = n("wall");
    let inner = off(&out, -wall);
    if inner.is_empty() || inner.area() < 1.0 {
        return Err(fail("hardware.err.tray_walls", &[("w", fnum(r6(wall))), ("x", fnum(r6(w))), ("y", fnum(r6(d)))]));
    }
    let mut tray = up(&out, hh, 0.0).subtract(&up(&inner, hh, floor));
    let (nl, nw) = (n("trL"), n("trW"));
    let div = n("trDiv");
    let cell = [(w - 2.0 * wall - (nl - 1.0) * div) / nl, (d - 2.0 * wall - (nw - 1.0) * div) / nw];
    if nl > 1.0 || nw > 1.0 {
        if (nl > 1.0 && !(cell[0] >= 2.0)) || (nw > 1.0 && !(cell[1] >= 2.0)) {
            return Err(fail(
                "hardware.err.tray_cells_small",
                &[("a", fnum(r6(js::max(0.0, cell[0])))), ("b", fnum(r6(js::max(0.0, cell[1]))))],
            ));
        }
        let keep = off(&inner, wall / 2.0);
        let spec = json!({"length": jv::num(w), "width": jv::num(d), "wall": jv::num(wall), "cellsL": jv::num(nl), "cellsW": jv::num(nw), "divider": jv::num(div)});
        let mut list: Vec<Manifold> = vec![tray];
        for [x0, x1, y0, y1] in divider_rects(&spec, wall / 2.0) {
            list.push(up(&rect(x0 + mid[0], y0 + mid[1], x1 + mid[0], y1 + mid[1]).intersect(&keep), hh - floor + E, floor - E));
        }
        tray = Manifold::union(&list).intersect(&up(&out, hh, 0.0));
    }
    let mut notch_depth = 0.0;
    if jv::s(f, "trNotch") == "two" {
        let along_x = w >= d;
        let loops = out.to_polygons();
        let hollow = inner.to_polygons();
        let (lo, hi) = if along_x { (b2min[0], b2max[0]) } else { (b2min[1], b2max[1]) };
        let nw_ = n("trNotchW");
        notch_depth = js::max(js::min(nw_ / 2.0, (hh - floor) * 0.6), js::min(2.0, hh - floor));
        for s in [-1.0, 1.0] {
            let end = if s < 0.0 { lo } else { hi };
            let flat = widest(&spans(&loops, end - s * js::min(wall / 2.0, 0.5), along_x));
            let max = flat.map_or(0.0, |fl| js::max(0.0, fl[1] - fl[0] - 2.0 * wall));
            let Some(flat) = flat.filter(|_| !(nw_ > max + 1e-9)) else {
                return Err(fail("hardware.err.tray_notch", &[("w", fnum(r6(nw_))), ("max", fnum(r6(max)))]));
            };
            let (vv, ww) = ((flat[0] + flat[1]) / 2.0, nw_ / 2.0);
            let (r, low) = (js::min(notch_depth, ww), hh - notch_depth);
            let mut reach = wall;
            for i in 0..=8 {
                let list = spans(&hollow, vv + ww * (1.0 - 1e-6) * (i as f64 / 4.0 - 1.0), !along_x);
                if let (Some(first), Some(last)) = (list.first(), list.last()) {
                    reach = js::max(reach, js::abs(end - if s < 0.0 { first[0] } else { last[1] }));
                }
            }
            reach = js::min(reach, (hi - lo) / 2.0 - 0.5);
            let mut prof: Vec<P2> = vec![[vv + ww, hh + 1.0], [vv - ww, hh + 1.0]];
            for (cx, a0) in [(vv - ww + r, std::f64::consts::PI), (vv + ww - r, 1.5 * std::f64::consts::PI)] {
                for i in 0..=(quarter as usize) {
                    let a = a0 + (std::f64::consts::PI / 2.0) * i as f64 / quarter;
                    let p = [cx + r * js::cos(a), low + r + r * js::sin(a)];
                    let q = prof[prof.len() - 1];
                    if js::hypot2(p[0] - q[0], p[1] - q[1]) > 1e-9 {
                        prof.push(p);
                    }
                }
            }
            let from = if s < 0.0 { end - 1.0 } else { end - reach - 0.05 };
            let len = reach + 1.05;
            let cut = if along_x {
                extrude(&cs(&[prof]), len).rotate(90.0, 0.0, 90.0).translate([from, 0.0, 0.0])
            } else {
                extrude(&cs(&[prof]), len).rotate(90.0, 0.0, 0.0).translate([0.0, from + len, 0.0])
            };
            tray = tray.subtract(&cut);
        }
    }
    if tray.status() != Status::NoError || tray.is_empty() {
        return Err(fail("hardware.err.not_solid", &[]));
    }

    // where it goes
    let place = |m: &Manifold, x: V3, y: V3, nn: V3, o: V3| m.transform_mat4(&v::basis_matrix(x, y, nn, o));
    let body = ctx.body.clone().ok_or_else(|| fail("hardware.err.tray_no_body", &[]))?;
    if source.is_some() {
        let there = place(&tray, ex, ey, ez, v::add(floor_at, v::mul(ez, 0.01)));
        if standing && c > 0.0 && there.intersect(&body).volume() > 0.01 {
            return Err(fail("hardware.err.tray_inside", &[]));
        }
    }
    let (bwmin, bwmax) = body.bounding_box();
    let mut far = f64::NEG_INFINITY;
    for i in 0..8usize {
        let p: V3 = std::array::from_fn(|k| if (i >> k) & 1 == 1 { bwmax[k] } else { bwmin[k] });
        far = js::max(far, v::dot(v::sub(p, lay.3), lay.0));
    }
    let (tbmin, tbmax) = tray.bounding_box();
    let beside = v::add(lay.3, v::add(v::mul(lay.0, far + n("gap") - tbmin[0]), v::mul(lay.1, -(tbmin[1] + tbmax[1]) / 2.0)));
    let show = jv::is_true(f.get("trShow"));
    let placed = if show {
        if !(c > 0.0) || !standing {
            return Err(fail("hardware.err.tray_show", &[]));
        }
        place(&tray, ex, ey, ez, v::add(floor_at, v::mul(ez, rest + SHOW_LIFT)))
    } else {
        place(&tray, lay.0, lay.1, lay.2, beside)
    };
    if placed.status() != Status::NoError || placed.is_empty() {
        return Err(fail("hardware.err.not_solid", &[]));
    }

    // the tray alone, lying flat at the origin, for its own file (the view's axes: y up)
    let flat = tray.translate([-(tbmin[0] + tbmax[0]) / 2.0, -(tbmin[1] + tbmax[1]) / 2.0, -tbmin[2]]);
    let g = flat.get_mesh();
    let np = g.num_prop as usize;
    let positions: Vec<Value> = (0..g.vert_properties.len() / np)
        .flat_map(|i| {
            let p = |k: usize| f64::from(g.vert_properties[i * np + k]);
            [jv::num(p(0)), jv::num(p(2)), jv::num(-p(1))]
        })
        .collect();
    let indices: Vec<Value> = g.tri_verts.iter().map(|i| json!(*i)).collect();
    let (rmin, rmax) = region.bounds();
    let info = json!({"tray": {
        "mesh": {"positions": positions, "indices": indices},
        "size": [jv::num(w), jv::num(d), jv::num(hh)],
        "cavity": [jv::num(rmax[0] - rmin[0]), jv::num(rmax[1] - rmin[1]), jv::num(depth)],
        "cells": jv::num(nl * nw), "cell": [jv::num(cell[0]), jv::num(cell[1])], "notch": jv::num(notch_depth), "zone": jv::num(zone), "rest": jv::num(rest),
        "inPlace": show, "lift": SHOW_LIFT, "volume": jv::num(tray.volume()),
    }});
    ctx.candidates.set(&jv::s(f, "id").to_string(), Vec::new());
    let _ = level;
    Ok(Out { tools: Some(vec![Tool { m: Rc::new(placed), op: "add".into(), surfs: Some(json!([])) }]), info: Some(info), ..Out::default() })
}
