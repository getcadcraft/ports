//! tool-tray-solid.js (0.17 MW.1532), the half that needs the manifold kernel: the pocket outline of a tool (`pocket_shape`), what stops a
//! tray from being made (`check_tray`), the tray itself (`tray_solid`), and arranging and fitting the tools (`arrange`, `fit_to_tools`).
//! The pure half (settings, places, recesses, body) is `cc_m3d::tool_tray`. Cross-section maths are cc-manifold's `CrossSection`; the booleans
//! are print-solid.js `booleanTris` (union of the parts; the keep minus the union of the cutters, each cutter its own closed skin).

use crate::gridbin_bool::{origin, to_manifold, tris_of_raw};
use cc_m3d::error::{Error, Res};
use cc_m3d::gridbin::{GRID, MAX_BIN_UNITS, P2, clean_fit, extent, foot_height, foot_levels, hole_skin, loft, ring_pts, volume};
use cc_m3d::tool_tray::{EDGE, Item, MAX_TOOLS, Settings, body_of, clean_settings, depth_of, holes_of, recess_points, transform};
use cc_manifold::{CrossSection, FillRule, JoinType, Manifold};
use serde_json::{Value, json};

type Tri = [[f64; 3]; 3];

/// One reason the tray cannot be made (`checkTray`'s `{code, i?, j?, max?, depth?, floor?, need?}`).
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// `depth`, `floor`, `outside`, `overlap`, `holes` or `holefit`
    pub code: &'static str,
    pub i: Option<usize>,
    pub j: Option<usize>,
    pub max: Option<f64>,
    pub depth: Option<f64>,
    pub floor: Option<f64>,
    pub need: Option<f64>,
}

impl Problem {
    fn new(code: &'static str) -> Self {
        Problem { code, i: None, j: None, max: None, depth: None, floor: None, need: None }
    }
    fn at(code: &'static str, i: usize) -> Self {
        Problem { i: Some(i), ..Problem::new(code) }
    }
}

/// `traySolid`'s refusals: `.code` (`none`, `many`, or a [`Problem`]'s code) with the problem's numbers, or the kernel's own failure.
#[derive(Clone, Debug, PartialEq)]
pub enum TrayError {
    Refused { code: &'static str, problem: Option<Box<Problem>> },
    Kernel(String),
}

fn refuse(code: &'static str) -> TrayError {
    TrayError::Refused { code, problem: None }
}
fn kernel(e: Error) -> TrayError {
    TrayError::Kernel(e.to_string())
}

fn fixed(x: f64, n: usize) -> f64 {
    cc_m3d::js::to_fixed(x, n).parse::<f64>().unwrap_or(x)
}

/// `rectCross(M, w, d, r)`: a rounded rectangle centred on the origin.
pub fn rect_cross(w: f64, d: f64, r: f64) -> CrossSection {
    CrossSection::new(&[ring_pts(0.0, 0.0, w / 2.0, d / 2.0, [r.max(0.0); 4])], FillRule::NonZero)
}

fn signed_area(p: &[P2]) -> f64 {
    let mut a = 0.0;
    for (i, q) in p.iter().enumerate() {
        let r = p.get((i + 1) % p.len()).unwrap_or(q);
        a += q[0] * r[1] - r[0] * q[1];
    }
    a / 2.0
}

/// `pocketShape(M, S, item)`: the tool's outline where it lies, grown by the clearance, with its recesses joined to it.
pub fn pocket_shape(s: &Settings, item: &Item) -> CrossSection {
    let t = transform(item);
    let mut pts: Vec<P2> = item.pts.iter().map(|p| t(*p)).collect();
    if signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    let mut cs = CrossSection::new(&[pts], FillRule::NonZero);
    if s.clearance > 0.0 {
        cs = cs.offset(s.clearance, JoinType::Round, 2.0, 48);
    }
    for [x, y] in recess_points(item) {
        cs = cs.add(&CrossSection::circle(s.recess_d / 2.0, 48).translate([x, y]));
    }
    cs.simplify(0.004)
}

/// `checkTray(M, S, items)`: what stops the tray from being made.
pub fn check_tray(s: &Settings, items: &[Item]) -> Vec<Problem> {
    let b = body_of(s);
    let mut out: Vec<Problem> = Vec::new();
    let mut shapes: Vec<CrossSection> = Vec::new();
    let inner = rect_cross(b.w - 2.0 * EDGE, b.d - 2.0 * EDGE, b.r - EDGE);
    for (i, item) in items.iter().enumerate() {
        let depth = depth_of(s, item);
        if !(depth > 0.0) {
            out.push(Problem::at("depth", i));
        } else if depth > b.max_depth + 1e-9 {
            out.push(Problem { max: Some(fixed(b.max_depth, 2).max(0.0)), ..Problem::at("floor", i) });
        }
        let cs = pocket_shape(s, item);
        let past = cs.subtract(&inner);
        shapes.push(cs);
        if past.area() > 0.01 {
            out.push(Problem::at("outside", i));
        }
    }
    if let Some(holes) = holes_of(s) {
        // the grid bin's own size check, then the material left between a hole and the lowest pocket floor
        let room = GRID.pitch / 2.0 - GRID.hole_spacing - 1.0;
        if holes.magnets != 0.0 && holes.fit.magnet_d > room {
            out.push(Problem { max: Some(room), ..Problem::new("holefit") });
        }
        let mut low: Option<usize> = None;
        for (i, item) in items.iter().enumerate() {
            if depth_of(s, item) > 0.0 && low.is_none_or(|l| items.get(l).is_some_and(|x| depth_of(s, item) > depth_of(s, x))) {
                low = Some(i);
            }
        }
        if let Some(l) = low.filter(|l| *l < items.len()) {
            let dl = items.get(l).map_or(0.0, |x| depth_of(s, x));
            let at = b.h - dl;
            let need = holes.deep + GRID.min_hole_material;
            // a pocket already refused as too deep for the body is not reported twice
            if at < need - 1e-9 && dl <= b.max_depth + 1e-9 {
                out.push(Problem {
                    depth: Some(fixed(holes.deep, 2)),
                    floor: Some(fixed(at, 2)),
                    need: Some(fixed(need, 2)),
                    ..Problem::at("holes", l)
                });
            }
        }
    }
    let boxes: Vec<([f64; 2], [f64; 2])> = shapes.iter().map(CrossSection::bounds).collect();
    for i in 0..shapes.len() {
        for j in (i + 1)..shapes.len() {
            let (Some(a), Some(b2)) = (boxes.get(i), boxes.get(j)) else { continue };
            if a.0[0] >= b2.1[0] || b2.0[0] >= a.1[0] || a.0[1] >= b2.1[1] || b2.0[1] >= a.1[1] {
                continue;
            }
            let (Some(si), Some(sj)) = (shapes.get(i), shapes.get(j)) else { continue };
            if si.intersect(sj).area() > 0.01 {
                out.push(Problem { j: Some(j), ..Problem::at("overlap", i) });
            }
        }
    }
    out
}

/// `extrudeTris(M, cs, z0, height)`: the cross-section's prism as triangles from `z0` up.
pub fn extrude_tris(cs: &CrossSection, z0: f64, height: f64) -> Vec<Tri> {
    let man = Manifold::extrude(&cs.to_polygons(), height, 0, 0.0, [1.0, 1.0]);
    let g = man.get_mesh();
    let np = usize::try_from(g.num_prop).unwrap_or(3);
    let p = |i: u32| -> [f64; 3] {
        let b = usize::try_from(i).unwrap_or(usize::MAX).saturating_mul(np);
        let v = |k: usize| g.vert_properties.get(b.saturating_add(k)).copied().map_or(f64::NAN, f64::from);
        [v(0), v(1), v(2) + z0]
    };
    g.tri_verts.as_chunks::<3>().0.iter().map(|&[a, b, c]| [p(a), p(b), p(c)]).collect()
}

/// `footHoles(U, V, holes, fit)` of grid-bin-solid.js: four closed skins under every foot.
pub fn foot_holes(u: i64, v: i64, holes: &str, fit: &cc_m3d::gridbin::Fit) -> Vec<Vec<Tri>> {
    let mut hs = Vec::new();
    for i in 0..u {
        for j in 0..v {
            let cx = (i as f64 - (u - 1) as f64 / 2.0) * GRID.pitch;
            let cy = (j as f64 - (v - 1) as f64 / 2.0) * GRID.pitch;
            for sx in [-1.0, 1.0] {
                for sy in [-1.0, 1.0] {
                    hs.push(hole_skin(cx + sx * GRID.hole_spacing, cy + sy * GRID.hole_spacing, -1.0, holes, fit, 0.0));
                }
            }
        }
    }
    hs
}

/// print-solid.js `booleanTris(M, parts, [], 'union')`.
fn join(parts: &[Vec<Tri>]) -> Res<Vec<Tri>> {
    let refs: Vec<&[Tri]> = parts.iter().map(Vec::as_slice).collect();
    let o = origin(&refs);
    let mut ms = Vec::new();
    for p in parts {
        ms.push(to_manifold(p, o)?);
    }
    let r = Manifold::union(&ms);
    if r.is_empty() {
        return Err(Error::Msg("empty".into()));
    }
    Ok(tris_of_raw(&r, o))
}

/// print-solid.js `booleanTris(M, [keep], cutters, 'subtract')`: each cutter is its own skin; the keep minus their union.
fn cut(keep: &[Tri], cutters: &[Vec<Tri>]) -> Res<Vec<Tri>> {
    let mut all: Vec<&[Tri]> = vec![keep];
    all.extend(cutters.iter().map(Vec::as_slice));
    let o = origin(&all);
    let a = to_manifold(keep, o)?;
    let mut bs = Vec::new();
    for c in cutters {
        bs.push(to_manifold(c, o)?);
    }
    let mut r = Manifold::union(&[a]);
    if !bs.is_empty() {
        r = r.subtract(&Manifold::union(&bs));
    }
    if r.is_empty() {
        return Err(Error::Msg("empty".into()));
    }
    Ok(tris_of_raw(&r, o))
}

/// What `traySolid` returns besides the triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayStats {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub volume: f64,
    pub removed: f64,
    pub triangles: usize,
    pub tools: usize,
    pub holes: f64,
    pub block: bool,
    pub units: Option<[f64; 3]>,
}

/// `traySolid({M, join, cut, settings, items})`: the tray (or grid block) with every pocket cut. Refuses with the JS's codes.
pub fn tray_solid(settings: &Value, items: &[Value]) -> Result<(Vec<Tri>, TrayStats), TrayError> {
    let s = clean_settings(settings);
    let items: Vec<Item> = items.iter().filter_map(cc_m3d::tool_tray::clean_item).collect();
    if items.is_empty() {
        return Err(refuse("none"));
    }
    if items.len() > MAX_TOOLS {
        return Err(TrayError::Refused {
            code: "many",
            problem: Some(Box::new(Problem { max: Some(MAX_TOOLS as f64), ..Problem::new("many") })),
        });
    }
    let b = body_of(&s);
    let problems = check_tray(&s, &items);
    if let Some(p) = problems.into_iter().next() {
        return Err(TrayError::Refused { code: p.code, problem: Some(Box::new(p)) });
    }
    let ring = ring_pts(0.0, 0.0, b.w / 2.0, b.d / 2.0, [b.r; 4]);
    let mut tris: Vec<Tri>;
    if s.block {
        let fit = clean_fit(&Value::Null);
        let mut parts: Vec<Vec<Tri>> = Vec::new();
        let (u, v) = (s.u as i64, s.v as i64);
        for i in 0..u {
            for j in 0..v {
                let cx = (i as f64 - (u - 1) as f64 / 2.0) * GRID.pitch;
                let cy = (j as f64 - (v - 1) as f64 / 2.0) * GRID.pitch;
                let rings: Vec<(f64, Vec<P2>)> =
                    foot_levels(&fit).into_iter().map(|(z, hw, r)| (z, ring_pts(cx, cy, hw, hw, [r; 4]))).collect();
                parts.push(loft(&rings));
            }
        }
        parts.push(loft(&[(foot_height(), ring.clone()), (b.h, ring)]));
        tris = join(&parts).map_err(kernel)?;
    } else {
        tris = loft(&[(0.0, ring.clone()), (b.h, ring)]);
    }
    let before = volume(&tris);
    let mut cutters: Vec<Vec<Tri>> = items
        .iter()
        .map(|item| {
            let cs = pocket_shape(&s, item);
            let depth = depth_of(&s, item);
            extrude_tris(&cs, b.h - depth, depth + 1.0)
        })
        .collect();
    let holes = holes_of(&s);
    if let Some(h) = &holes {
        cutters.extend(foot_holes(s.u as i64, s.v as i64, h.kind, &h.fit));
    }
    tris = cut(&tris, &cutters).map_err(kernel)?;
    let e = extent(&tris);
    let vol = volume(&tris);
    let stats = TrayStats {
        width: e.width,
        depth: e.depth,
        height: e.height,
        volume: vol,
        removed: before - vol,
        triangles: tris.len(),
        tools: items.len(),
        holes: holes.map_or(0.0, |h| h.magnets + h.screws),
        block: s.block,
        units: s.block.then_some([s.u, s.v, s.n]),
    };
    Ok((tris, stats))
}

/// `boundsOfShape(M, S, item)`: the pocket outline's box, `(min, max)`.
pub fn bounds_of_shape(s: &Settings, item: &Item) -> ([f64; 2], [f64; 2]) {
    pocket_shape(s, item).bounds()
}

/// What `arrange` returns: the tools as placed and the indexes of those that did not fit.
#[derive(Clone, Debug, PartialEq)]
pub struct Arranged {
    pub items: Vec<Item>,
    pub unfit: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Turn {
    angle: f64,
    w: f64,
    d: f64,
    cx: f64,
    cy: f64,
}
#[derive(Clone, Copy)]
struct Free {
    x: f64,
    y: f64,
    w: f64,
    d: f64,
}
#[derive(Clone, Copy)]
struct Best {
    t: Turn,
    x: f64,
    y: f64,
    w: f64,
    d: f64,
    score: [f64; 2],
}

/// `arrange(M, S, items)`: pack the pockets' boxes into the top with `gap` between them (and to the edge), largest first; a quarter turn where
/// that fits better. What does not fit stays where it was and is listed.
pub fn arrange(s: &Settings, items: &[Item]) -> Arranged {
    let b = body_of(s);
    let edge = s.gap.max(EDGE);
    let gap = s.gap.max(0.05);
    let (ww, dd) = (b.w - 2.0 * edge, b.d - 2.0 * edge);
    let mut out: Vec<Item> = items.to_vec();
    let mut unfit: Vec<usize> = Vec::new();
    let mut prepared: Vec<(usize, [Turn; 2])> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let turn = |add: f64| {
                let t = Item { x: 0.0, y: 0.0, angle: (item.angle + add) % 360.0, ..item.clone() };
                let (lo, hi) = bounds_of_shape(s, &t);
                Turn { angle: t.angle, w: hi[0] - lo[0], d: hi[1] - lo[1], cx: (lo[0] + hi[0]) / 2.0, cy: (lo[1] + hi[1]) / 2.0 }
            };
            (i, [turn(0.0), turn(90.0)])
        })
        .collect();
    prepared.sort_by(|a, c| {
        let ka = a.1[0].w * a.1[0].d;
        let kc = c.1[0].w * c.1[0].d;
        kc.partial_cmp(&ka).unwrap_or(std::cmp::Ordering::Equal)
    });
    // free rectangles (from the back left corner), each placed box padded by the gap
    let mut free = vec![Free { x: 0.0, y: 0.0, w: ww + gap, d: dd + gap }];
    let mut placed: Vec<(usize, Best)> = Vec::new();
    for (pi, turns) in &prepared {
        let mut best: Option<Best> = None;
        for t in turns {
            for f in &free {
                let (w, d) = (t.w + gap, t.d + gap);
                if w > f.w + 1e-6 || d > f.d + 1e-6 {
                    continue;
                }
                let score = [f.y + d, f.x];
                let better = match &best {
                    None => true,
                    Some(bb) => score[0] < bb.score[0] - 1e-6 || ((score[0] - bb.score[0]).abs() <= 1e-6 && score[1] < bb.score[1]),
                };
                if better {
                    best = Some(Best { t: *t, x: f.x, y: f.y, w, d, score });
                }
            }
        }
        let Some(best) = best else {
            unfit.push(*pi);
            continue;
        };
        placed.push((*pi, best));
        let mut next: Vec<Free> = Vec::new();
        for f in &free {
            if best.x >= f.x + f.w || best.x + best.w <= f.x || best.y >= f.y + f.d || best.y + best.d <= f.y {
                next.push(*f);
                continue;
            }
            if best.x > f.x {
                next.push(Free { x: f.x, y: f.y, w: best.x - f.x, d: f.d });
            }
            if best.x + best.w < f.x + f.w {
                next.push(Free { x: best.x + best.w, y: f.y, w: f.x + f.w - best.x - best.w, d: f.d });
            }
            if best.y > f.y {
                next.push(Free { x: f.x, y: f.y, w: f.w, d: best.y - f.y });
            }
            if best.y + best.d < f.y + f.d {
                next.push(Free { x: f.x, y: best.y + best.d, w: f.w, d: f.y + f.d - best.y - best.d });
            }
        }
        free = next
            .iter()
            .enumerate()
            .filter(|(i, a)| {
                !next.iter().enumerate().any(|(j, c)| {
                    *i != j
                        && a.x >= c.x - 1e-9
                        && a.y >= c.y - 1e-9
                        && a.x + a.w <= c.x + c.w + 1e-9
                        && a.y + a.d <= c.y + c.d + 1e-9
                        && (j < *i || a.w * a.d < c.w * c.d)
                })
            })
            .map(|(_, a)| *a)
            .collect();
    }
    // the whole arrangement is set in the middle of the top; "front" of the packing is the back of the tray
    let used_w = placed.iter().fold(0.0_f64, |m, (_, p)| m.max(p.x + p.w - gap));
    let used_d = placed.iter().fold(0.0_f64, |m, (_, p)| m.max(p.y + p.d - gap));
    for (i, p) in &placed {
        if let Some(o) = out.get_mut(*i) {
            o.angle = p.t.angle;
            o.x = fixed(-used_w / 2.0 + p.x + p.t.w / 2.0 - p.t.cx, 3);
            o.y = fixed(used_d / 2.0 - p.y - p.t.d / 2.0 - p.t.cy, 3);
        }
    }
    unfit.sort_unstable();
    Arranged { items: out, unfit }
}

/// `fitToTools(M, S, items)`: the tray (or the block's units) and its height set to hold the tools as they lie now, with the gap round them.
/// Returns the settings as `cleanSettings` makes them from the changed record, and the re-centred tools.
pub fn fit_to_tools(s: &Settings, items: &[Item]) -> (Settings, Vec<Item>) {
    if items.is_empty() {
        return (s.clone(), items.to_vec());
    }
    let boxes: Vec<([f64; 2], [f64; 2])> = items.iter().map(|it| bounds_of_shape(s, it)).collect();
    let x0 = boxes.iter().fold(f64::INFINITY, |m, b| m.min(b.0[0]));
    let x1 = boxes.iter().fold(f64::NEG_INFINITY, |m, b| m.max(b.1[0]));
    let y0 = boxes.iter().fold(f64::INFINITY, |m, b| m.min(b.0[1]));
    let y1 = boxes.iter().fold(f64::NEG_INFINITY, |m, b| m.max(b.1[1]));
    let edge = s.gap.max(EDGE);
    let (w, d) = (x1 - x0 + 2.0 * edge, y1 - y0 + 2.0 * edge);
    let deep = items.iter().fold(f64::NEG_INFINITY, |m, it| m.max(depth_of(s, it)));
    let fit = clean_fit(&Value::Null);
    let units = |mm: f64| ((mm + 2.0 * fit.clearance) / GRID.pitch - 1e-6).ceil().clamp(1.0, MAX_BIN_UNITS as f64);
    // the least a pocket floor may sit above the bottom: the floor over the feet, or what the holes under them need
    let under = (foot_height() + s.floor).max(holes_of(s).map_or(0.0, |h| h.deep + GRID.min_hole_material));
    let mut r = record_of(s);
    if s.block {
        r.insert("u".into(), json!(units(w)));
        r.insert("v".into(), json!(units(d)));
        r.insert("n".into(), json!(s.n.max(((deep + under) / GRID.unit - 1e-6).ceil())));
    } else {
        r.insert("l".into(), json!((w - 1e-6).ceil()));
        r.insert("w".into(), json!((d - 1e-6).ceil()));
        r.insert("h".into(), json!(s.h.max((deep + s.floor - 1e-6).ceil())));
    }
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let moved = items.iter().map(|it| Item { x: fixed(it.x - mx, 3), y: fixed(it.y - my, 3), ..it.clone() }).collect();
    (clean_settings(&Value::Object(r)), moved)
}

/// The settings as the record they were cleaned from (`{...S}`).
fn record_of(s: &Settings) -> serde_json::Map<String, Value> {
    let mut r = serde_json::Map::new();
    r.insert("kind".into(), json!(if s.block { "block" } else { "tray" }));
    for (k, v) in [
        ("l", s.l),
        ("w", s.w),
        ("h", s.h),
        ("radius", s.radius),
        ("floor", s.floor),
        ("u", s.u),
        ("v", s.v),
        ("n", s.n),
        ("clearance", s.clearance),
        ("depth", s.depth),
        ("gap", s.gap),
        ("recessD", s.recess_d),
        ("magnetD", s.magnet_d),
        ("magnetH", s.magnet_h),
        ("screwD", s.screw_d),
        ("screwH", s.screw_h),
    ] {
        r.insert(k.into(), json!(v));
    }
    r.insert("holes".into(), json!(s.holes));
    r
}
