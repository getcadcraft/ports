//! fanplate-mesh.js (0.17.0): the mesh kernel's fan mount, fan blank and monitor plate (the sizes and rules are in `fanplate`).
//! `fanplate_solid(f, lib, body, frame)` → the solid in the hardware feature's own frame (z up from the plane). A fan mount's solid is the CUTTER (the
//! screw holes and the open parts of the opening), pushed as deep as the wall under the face unless a depth is typed. The wall is measured in the part
//! before the cut: rays from just under the face round each screw hole and round the opening's rim. A ray that does not start inside the part means the
//! mount falls off the face, and the feature is refused.

use crate::cellgrid_mesh::{CellOpts, cell_outlines};
use crate::fanplate::{fan_holes, fan_sizes, fanblank_geometry, plate_hole, plate_holes};
use crate::hardware_mesh_rows::cast_wall;
use crate::hw_lib::{Lib, P2};
use crate::i18n::F;
use crate::js;
use crate::jv;
use crate::seatpad_mesh::Say;
use crate::vec::{self as v, Frame};
use cc_manifold::{CrossSection, Manifold, OpType};
use serde_json::{Value, json};

fn n(f: &Value, k: &str) -> f64 {
    jv::n(f, k)
}

/// What `fanplateSolid` made: the solid, what it tells about itself and a warning.
pub struct Made {
    pub m: Manifold,
    pub info: Option<Value>,
    pub warn: Option<String>,
}

/// `wallUnder(f, s, lib)`: the wall under the face for a mount of sizes `s` → `(depth, even)`, or none when a sample point is not over the part.
fn wall_under(f: &Value, spacing: f64, hole: f64, open: f64, body: &Manifold, frame: &Frame) -> Option<(f64, bool)> {
    let gm = body.get_mesh();
    let np = (gm.num_prop as usize).max(1);
    let nv = gm.vert_properties.len() / np;
    let at = jv::arr(f.get("at"));
    let at_n = |i: usize| jv::as_num(at.get(i)).unwrap_or(f64::NAN);
    let a = {
        let x = n(f, "angle");
        if x.is_nan() || x == 0.0 { 0.0 } else { x * std::f64::consts::PI / 180.0 }
    };
    let (ca, sa) = (js::cos(a), js::sin(a));
    let mut p = vec![0.0f64; nv * 3];
    for i in 0..nv {
        let g = |k: usize| f64::from(gm.vert_properties.get(i * np + k).copied().unwrap_or(0.0));
        let w = [g(0) - frame.o[0], g(1) - frame.o[1], g(2) - frame.o[2]];
        let (u, vv) = (v::dot(w, frame.x) - at_n(0), v::dot(w, frame.y) - at_n(1));
        p[i * 3] = u * ca + vv * sa;
        p[i * 3 + 1] = vv * ca - u * sa;
        p[i * 3 + 2] = -v::dot(w, frame.n);
    }
    let idx: Vec<usize> = gm.tri_verts.iter().map(|x| *x as usize).collect();
    let all: Vec<usize> = (0..idx.len()).step_by(3).collect();
    let mut pts: Vec<P2> = Vec::new();
    let mut ring = |cx: f64, cy: f64, r: f64, cnt: usize| {
        for i in 0..cnt {
            let q = 2.0 * std::f64::consts::PI * (i as f64 + 0.5) / cnt as f64 + 0.0011;
            pts.push([cx + r * js::cos(q), cy + r * js::sin(q)]);
        }
    };
    for [x, y] in fan_holes(spacing) {
        ring(x, y, hole / 2.0 + 0.2, 8);
    }
    ring(0.0, 0.0, open / 2.0 + 0.2, 24);
    let mut d: Vec<f64> = Vec::new();
    for [x, y] in pts {
        let w = cast_wall(&p, &idx, -1.0, &all, [x, y, 1e-3], [0.0, 0.0, 1.0]);
        if !(w > 0.0) {
            return None;
        }
        d.push(w + 1e-3);
    }
    let mut sorted = d.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let depth = sorted.get(sorted.len() / 2).copied()?;
    Some((depth, d.iter().all(|v| js::abs(v - depth) < 0.05)))
}

/// `fanplateSolid(f, lib)`: the solid of a fan mount (the cutter), a fan blank or a monitor plate. `body` is the part as it is now (a mount needs it), `frame`
/// the plane. A refusal is `Err` with its words (`say`).
pub fn fanplate_solid(f: &Value, lib: &Lib, body: Option<&Manifold>, frame: &Frame, say: Say) -> Result<Made, String> {
    let e = lib.e;
    let disc = |r: f64, x: f64, y: f64| lib.poly(&[lib.circle(r).into_iter().map(|[a, b]| [a + x, b + y]).collect()]);
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| lib.poly(&[vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]);
    let rounded = |l: f64, w: f64, r: f64| -> CrossSection {
        if !(r > 0.0) {
            return rect(-l / 2.0, -w / 2.0, l / 2.0, w / 2.0);
        }
        let cnt = js::max(4.0, js::round(lib.res as f64 / 4.0)) as usize;
        let mut pts: Vec<P2> = Vec::new();
        for [cx, cy, a0] in [
            [l / 2.0 - r, -w / 2.0 + r, -0.5],
            [l / 2.0 - r, w / 2.0 - r, 0.0],
            [-l / 2.0 + r, w / 2.0 - r, 0.5],
            [-l / 2.0 + r, -w / 2.0 + r, 1.0],
        ] {
            for i in 0..=cnt {
                let a = std::f64::consts::PI * (a0 + 0.5 * i as f64 / cnt as f64);
                let p = [cx + r * js::cos(a), cy + r * js::sin(a)];
                if pts.last().is_none_or(|q| js::hypot2(p[0] - q[0], p[1] - q[1]) > 1e-9) {
                    pts.push(p);
                }
            }
        }
        lib.poly(&[pts])
    };
    let join = |list: Vec<CrossSection>| -> CrossSection {
        if list.len() == 1 {
            list.into_iter().next().unwrap_or_else(|| CrossSection::new(&[], cc_manifold::FillRule::Positive))
        } else {
            CrossSection::batch_boolean(&list, OpType::Add)
        }
    };
    let bar = |w: f64, r: f64, deg: f64| rect(-r - w, -w / 2.0, r + w, w / 2.0).rotate(deg);
    let kind = jv::s(f, "kind");
    if kind == "monitorplate" {
        let holes = join(plate_holes(f).into_iter().map(|[x, y]| disc(plate_hole(f) / 2.0, x, y)).collect());
        return Ok(Made {
            m: lib.up(&rounded(n(f, "length"), n(f, "width"), n(f, "radius")).subtract(&holes), n(f, "thick"), 0.0),
            info: None,
            warn: None,
        });
    }
    if kind == "fanblank" {
        let g = fanblank_geometry(f).ok_or_else(|| say("hardware.err.fan_room", &[]))?;
        let holes = join(fan_holes(g.s.spacing).into_iter().map(|[x, y]| disc(g.s.hole / 2.0, x, y)).collect());
        let block = lib.up(&rounded(g.s.size, g.s.size, g.corner).subtract(&holes), n(f, "height"), 0.0);
        let ring = disc(g.s.open / 2.0, 0.0, 0.0).subtract(&disc(g.hub / 2.0, 0.0, 0.0));
        return Ok(Made { m: block.subtract(&lib.up(&ring, g.recess + e, n(f, "height") - g.recess)), info: None, warn: None });
    }
    // the fan mount's cutter
    let s = fan_sizes(f).ok_or_else(|| say("hardware.err.fan_room", &[]))?;
    let r = s.open / 2.0;
    let room = || say("hardware.err.fan_room", &[("size", F::N(s.size))]);
    let body = body.filter(|b| !b.is_empty()).ok_or_else(room)?;
    let wall = wall_under(f, s.spacing, s.hole, s.open, body, frame).ok_or_else(room)?;
    let mut air = disc(r, 0.0, 0.0);
    let (rib, gap) = (n(f, "rib"), n(f, "air"));
    match jv::s(f, "grille") {
        "rings" => {
            let mut rings: Vec<CrossSection> = Vec::new();
            let mut outer = r;
            let mut guard = 0;
            while outer > 1e-6 && guard < 100_000 {
                let inner = outer - gap;
                rings.push(if inner > 1e-6 { disc(outer, 0.0, 0.0).subtract(&disc(inner, 0.0, 0.0)) } else { disc(outer, 0.0, 0.0) });
                outer -= gap + rib;
                guard += 1;
            }
            air = join(rings).subtract(&join(vec![bar(rib, r, 0.0), bar(rib, r, 90.0)]));
        }
        "bars" => {
            let pitch = gap + rib;
            let cnt = ((r / pitch).ceil() + 1.0).max(0.0) as i64;
            let slats: Vec<CrossSection> =
                (-cnt..=cnt).map(|i| rect(-r - 1.0, i as f64 * pitch - rib / 2.0, r + 1.0, i as f64 * pitch + rib / 2.0)).collect();
            air = air.subtract(&join(slats));
        }
        "hex" => {
            let grid_f = json!({"shape": "hexagon", "size": jv::num(n(f, "cell")), "wall": jv::num(rib), "margin": 0, "angle": 0, "at": [0, 0], "edge": "clip", "layout": "staggered"});
            let fail = |key: &str, _: &[(&str, F)]| {
                say(if key == "cellgrid.err.too_many" { "hardware.err.fan_cells_many" } else { "hardware.err.fan_cells_none" }, &[])
            };
            let grid = cell_outlines(
                &[lib.circle(r)],
                &grid_f,
                &CellOpts { res: Some(lib.res as f64), fail: Some(&fail), ..CellOpts::default() },
            )?;
            let loops: Vec<Vec<P2>> = grid.cells.iter().flat_map(|c| c.loops.clone()).collect();
            air = lib.poly(&loops);
        }
        _ => {}
    }
    let guards = n(f, "guard");
    if guards > 0.0 {
        let list: Vec<CrossSection> = (0..guards as usize).map(|i| bar(rib, r, 180.0 * i as f64 / guards)).collect();
        air = air.subtract(&join(list));
    }
    if air.is_empty() {
        return Err(say("hardware.err.fan_cells_none", &[]));
    }
    let mut parts = vec![air];
    parts.extend(fan_holes(s.spacing).into_iter().map(|[x, y]| disc(s.hole / 2.0, x, y)));
    let cs = join(parts);
    let typed = n(f, "depth") > 0.0;
    let depth = if typed { n(f, "depth") } else { wall.0 };
    let m = lib.up(&cs, depth + 0.02, -0.01);
    Ok(Made {
        m,
        info: Some(
            json!({"fan": {"depth": jv::num(depth), "measured": !typed, "spacing": jv::num(s.spacing), "hole": jv::num(s.hole), "open": jv::num(s.open)}}),
        ),
        warn: if typed || wall.1 { None } else { Some(say("hardware.warn.fan_wall", &[("depth", F::S(js::fmt_fixed(depth, 3)))])) },
    })
}
