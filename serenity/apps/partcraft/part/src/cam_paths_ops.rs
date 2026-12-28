//! cam-paths.js (0.17.0): the operations themselves, on the operation context ([`crate::cam_ctx::Ctx`]) and the path recorder
//! ([`crate::cam_paths::Path`]): `opFace`, `opPocket` (with `keepMiddle`, `clearLevel`, `rasterLevel`), `opContour` (with
//! `contourDrawn`, `contourOpen`, `contourCorners`, the leads and the tabs), `opDrill`, `opChamfer`, `opAdaptive`, and the
//! helpers bound to the context: `drawnShapes`, `pocketRegions`, `outlineSets`, `warnOnce` (on `Ctx`), `drillList`,
//! `pinHoleList`, `drilledHoles`. Moves are the JSON the posts read.

use crate::cam::{pin_dia_of, pin_problem};
use crate::cam_adaptive::{AdaptiveOpts, adaptive_passes};
use crate::cam_ctx::Ctx;
use crate::cam_cycle::{CYCLE_TOOL, HOLE_CYCLES, peck_steps};
use crate::cam_fixes::{flute_fix, stickout_fix};
use crate::cam_geo::stock_loop;
use crate::cam_holes::{in_diameter_range, order_holes, travel_of};
use crate::cam_kin::is_tilted;
use crate::cam_lead::{LEAD_LENGTH, LeadClear, height_under, lead_clear, new_lead};
use crate::cam_materials::material_of;
use crate::cam_model::{EdgeLoop, Model};
use crate::cam_offset as o;
use crate::cam_ops::{HOLE_ROOM, detail_of, has_detail, inside_along, offset_tree, raster_passes, safe_link};
use crate::cam_paths::{Heights, PECK_MIN, Path, lead_arcs, lead_open, levels, safe_air_line};
use crate::cam_relief::relieve_loop;
use crate::cam_tabs::{
    Tri, TriTab, arc_of, check_tab, corner_spans, follow_tri, point_at_share, share_of_point, tab_pieces, tangent_at_arc, tri_floor,
    tri_height, zones_of,
};
use crate::cam_tools::{kind_mills, profile};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;
use std::rc::Rc;

type P2 = [f64; 2];
type R = Result<(), String>;

// ---------------------------------------------------------------- small helpers

fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn pp2(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn pk(v: &Value, k: &str) -> P2 {
    pp2(v.get(k))
}
fn dist(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn loops_val(l: &[Vec<Value>]) -> Value {
    Value::Array(l.iter().map(|x| Value::Array(x.clone())).collect())
}
fn loops_of_val(v: Option<&Value>) -> Vec<Vec<Value>> {
    jv::arr(v).iter().map(|l| jv::arr(Some(l)).to_vec()).collect()
}
fn opt_f(v: Option<&Value>) -> Option<f64> {
    match v {
        None | Some(Value::Null) => None,
        v => Some(jv::as_num(v).unwrap_or(f64::NAN)),
    }
}
fn truthy_p(p: &Value, k: &str) -> bool {
    jv::truthy(p.get(k))
}
fn pts_of(prims: &[Value]) -> Vec<P2> {
    let mut v = Vec::new();
    for q in prims {
        let mut s = o::sample_prim(q, 0.02, 1.0);
        s.pop();
        v.extend(s);
    }
    v
}
fn round3(q: P2) -> Value {
    jv::pt2([js::fixed_num(q[0], 3), js::fixed_num(q[1], 3)])
}
fn pts_view(prims: &[Value]) -> Value {
    Value::Array(pts_of(prims).into_iter().map(round3).collect())
}
fn is_mill(tool: &Value) -> bool {
    kind_mills(jv::s(tool, "kind"))
}
fn heights(ctx: &Ctx, p: &Value, gt: Option<f64>, gb: Option<f64>) -> Heights {
    let st = ctx.model.stock.max[2];
    let h = crate::cam_paths::heights(p, st, gt, gb);
    let clearance = ctx.lifted(st + pn(p, "clearance"));
    let retract = ctx.lifted(js::min(clearance, st + pn(p, "retract")));
    Heights { clearance, retract, feed: h.feed, top: h.top, bottom: h.bottom }
}

/// `relieved(loop, ro, ctx, closed)` over a counter the caller adds to `ctx.info.reliefs`.
fn relieved(l: &[Value], ro: Option<&Value>, closed: bool, count: &std::cell::Cell<usize>) -> Vec<Value> {
    if ro.is_none() {
        return l.to_vec();
    }
    let (lp, n) = relieve_loop(l, ro, closed);
    if closed && n > 0 {
        count.set(js::max(count.get() as f64, n as f64) as usize);
    }
    lp
}
fn flush_reliefs(ctx: &mut Ctx, c: &std::cell::Cell<usize>) {
    if c.get() > 0 {
        ctx.info_max("reliefs", c.get() as f64);
    }
}

// ---------------------------------------------------------------- triangular tabs (cam-paths.js triOf, runTri, followFloor)

/// `triOf(p, tool, loop, pts, count, tabTop)`.
fn tri_of(p: &Value, tool_d: f64, lp: &[Value], pts: Option<&[P2]>, count: f64, tab_top: f64) -> Option<Tri> {
    if jv::s(p, "tabShape") != "triangle" {
        return None;
    }
    let l = o::loop_length(lp);
    let flat = tool_d;
    let tw = pn(p, "tabWidth");
    let centres: Vec<f64> = match pts {
        Some(ps) => ps.iter().map(|c| arc_of(lp, *c)).collect(),
        None => {
            if (tw + flat) * count < l {
                (0..js::count(count, 5_000_000)).map(|k| ((js::f(k) + 0.5) * l) / count).collect()
            } else {
                Vec::new()
            }
        }
    };
    if centres.is_empty() { None } else { Some(Tri { centres, l, tw, flat, base: tab_top - pn(p, "tabHeight"), peak: tab_top }) }
}

/// `runTri(P, prims, z0, z1, tri, sp, along, ro, ctx)`.
fn run_tri(
    pa: &mut Path,
    prims: &[Value],
    z0: f64,
    z1: f64,
    tri: &Tri,
    sp: &Value,
    along: f64,
    ro: Option<&Value>,
    count: &std::cell::Cell<usize>,
) -> R {
    for s in follow_tri(prims, z0, z1, tri) {
        pa.feed_z(s.z0, pn(sp, "plunge"))?;
        let flat = (s.z1 - s.z0).abs() < 1e-9;
        if !s.lifted && flat {
            pa.loop_(&relieved(&s.prims, ro, false, count), s.z0, along);
        } else {
            pa.ramp(
                &s.prims,
                s.z0,
                s.z1,
                if flat {
                    pn(sp, "feed")
                } else if s.lifted {
                    pn(sp, "plunge")
                } else {
                    along
                },
            );
        }
    }
    Ok(())
}

/// A run for the detail bit: prims, closed, a depth of its own and a floor function (the main bit's tabs).
#[derive(Clone)]
struct RunF {
    prims: Vec<Value>,
    closed: bool,
    z: Option<f64>,
    floor: Option<Rc<dyn Fn(P2) -> f64>>,
}
fn runs_of(v: &[Value]) -> Vec<RunF> {
    v.iter()
        .map(|r| RunF { prims: jv::arr(r.get("prims")).to_vec(), closed: jv::truthy(r.get("closed")), z: opt_f(r.get("z")), floor: None })
        .collect()
}

/// `followFloor(P, run, zz, sp)`.
fn follow_floor(pa: &mut Path, run: &RunF, zz: f64, sp: &Value) -> R {
    let Some(floor) = &run.floor else { return Ok(()) };
    let s0 = pk(run.prims.first().ok_or("empty run")?, "s");
    pa.feed_z(js::max(zz, floor(s0)), pn(sp, "plunge"))?;
    for pr in &run.prims {
        let n = js::count(js::max(1.0, (o::length_of(pr) / 0.25).ceil()), 5_000_000);
        for k in 1..=n {
            let q = o::point_at(pr, js::f(k) / js::f(n));
            let z = js::max(zz, floor(q));
            let cur = pa.pos.map_or(f64::NAN, |p| p[2]);
            pa.feed(q[0], q[1], z, if (z - cur).abs() > 1e-9 { pn(sp, "plunge") } else { pn(sp, "feed") });
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- entries

/// `enterAlong(P, prims, z, zFrom, p, sp, ctx)`.
fn enter_along(pa: &mut Path, ctx: &mut Ctx, prims: &[Value], z: f64, z_from: f64, p: &Value, sp: &Value) -> R {
    let mut e = 0.0;
    let r = crate::cam_paths::enter_along(pa, prims, z, z_from, p, sp, &mut e);
    ctx.info_add("entries", e);
    Ok(r?)
}

/// `cutRuns(P, at, zs, h, p, sp, ctx)`: open runs and loops at every depth, one entry each.
fn cut_runs(pa: &mut Path, ctx: &mut Ctx, at: &dyn Fn(f64) -> Vec<RunF>, zs: &[f64], h: &Heights, p: &Value, sp: &Value) -> R {
    let mut z_from = h.top;
    for &z in zs {
        for run in at(z) {
            let first = run.prims.first().ok_or("Cannot read properties of undefined (reading 's')")?;
            let s = pk(first, "s");
            let zz = run.z.unwrap_or(z);
            if pa.pos.is_none() {
                pa.rapid(s[0], s[1], h.clearance);
            }
            pa.rapid_z(h.retract);
            pa.rapid(s[0], s[1], h.retract);
            let from = js::max(z_from, zz);
            pa.rapid_z(from + pn(p, "feedHeight"));
            if run.floor.is_some() {
                follow_floor(pa, &run, zz, sp)?;
                continue;
            }
            enter_along(pa, ctx, &run.prims, zz, from, p, sp)?;
            pa.loop_(&run.prims, zz, pn(sp, "feed"));
        }
        z_from = z;
    }
    if pa.pos.is_some() {
        pa.rapid_z(h.retract);
    }
    Ok(())
}

// ---------------------------------------------------------------- shapes of a drawing

/// `ENGRAVE_DEPTH`: mm below the sketch's face, when a Contour holds only open curves and strokes.
pub const ENGRAVE_DEPTH: f64 = 0.2;

/// What `drawnShapes(op, ctx)` answers.
pub struct Drawn {
    /// the picked shapes in the work frame (`{...l, prims}`)
    pub picked: Vec<Value>,
    all: Vec<Value>,
    map: (P2, P2, P2),
    pub z: f64,
    pub bottom: f64,
    pub through: bool,
    pub face: f64,
}
impl Drawn {
    /// `holeIn(l)`: the shapes directly inside a picked shape.
    pub fn hole_in(&self, l: &Value) -> Vec<Vec<Value>> {
        self.all
            .iter()
            .filter(|x| jv::strict_eq(x.get("parent"), l.get("id")))
            .map(|x| crate::cam_2d::place_loop(jv::arr(x.get("prims")), self.map.0, self.map.1, self.map.2))
            .collect()
    }
}

/// `drawnShapes(op, ctx)`: the picked shapes of `op.geo.sketch` in the work frame, with the depth the person typed.
pub fn drawn_shapes(op: &Value, ctx: &Ctx) -> Result<Drawn, String> {
    let model = &ctx.model;
    let src = &op["geo"]["sketch"];
    let Some(sk) = ctx.sketches.iter().find(|x| jv::strict_eq(x.get("id"), src.get("id"))) else { return Err(t("mfg.sk.gone", &[])) };
    let f = &sk["frame"];
    let fo = pv3(f.get("o"));
    let a = model.to_m(fo);
    let rel = |v: [f64; 3]| {
        let b = model.to_m([fo[0] + v[0], fo[1] + v[1], fo[2] + v[2]]);
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
    };
    if (rel(pv3(f.get("n")))[2].abs() - 1.0).abs() > 1e-9 {
        return Err(t("mfg.sk.not_square", &[]));
    }
    let u = rel(pv3(f.get("x")));
    let v = rel(pv3(f.get("y")));
    let map = ([a[0], a[1]], [u[0], u[1]], [v[0], v[1]]);
    let found = crate::cam_2d::loops_of(&sk["sketch"], crate::cam_2d::FLAT_TOL);
    let all: Vec<Value> = jv::arr(found.get("loops")).to_vec();
    let chains: Vec<Value> = jv::arr(found.get("chains")).to_vec();
    let mut picked = Vec::new();
    for id in jv::arr(src.get("loops")) {
        let l = all
            .iter()
            .find(|x| jv::strict_eq(x.get("id"), Some(id)))
            .or_else(|| chains.iter().find(|x| jv::strict_eq(x.get("id"), Some(id))));
        let Some(l) = l else { return Err(t("mfg.sk.shape_gone", &[])) };
        let mut c = l.clone();
        jv::set(&mut c, "prims", Value::Array(crate::cam_2d::place_loop(jv::arr(l.get("prims")), map.0, map.1, map.2)));
        picked.push(c);
    }
    let stock_top = model.stock.max[2];
    let stock_bottom = model.stock.min[2];
    let top = opt_f(op["params"].get("top")).unwrap_or(stock_top);
    let bottom = match opt_f(src.get("depth")) {
        None => stock_bottom,
        Some(d) => top - d,
    };
    Ok(Drawn { picked, all, map, z: top, bottom, through: bottom <= stock_bottom + 1e-6, face: a[2] })
}
fn pv3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// A region to pocket (`pocketRegions`).
#[derive(Clone)]
pub struct Region {
    pub loops: Vec<Vec<Value>>,
    pub bottom: f64,
    pub through: bool,
    pub open: bool,
    pub use_: Option<String>,
    pub what: String,
}

/// `pocketRegions(op, ctx)`.
pub fn pocket_regions(op: &Value, ctx: &Ctx, tool: &Value) -> Result<Vec<Region>, String> {
    let model = &ctx.model;
    if jv::truthy(op["geo"].get("sketch")) {
        let g = drawn_shapes(op, ctx)?;
        if g.picked.iter().any(|l| jv::truthy(l.get("open"))) {
            return Err(t("mfg.sk.open_pocket", &[]));
        }
        let src = &op["geo"]["sketch"];
        return Ok(g
            .picked
            .iter()
            .map(|l| {
                let mut ls = vec![jv::arr(l.get("prims")).to_vec()];
                ls.extend(g.hole_in(l));
                let id = js::str_of(l.get("id"));
                Region {
                    loops: o::orient_region(&ls),
                    bottom: g.bottom,
                    through: g.through,
                    open: false,
                    use_: src.get("use").and_then(|u| u.get(&id)).and_then(|v| v.as_str()).map(|s| s.to_string()),
                    what: t("mfg.sk.shape", &[]),
                }
            })
            .collect());
    }
    let mut out = Vec::new();
    let rad = pn(tool, "d") / 2.0;
    for r in jv::arr(op["geo"].get("faces")) {
        let i = model.face_index(r);
        if i < 0 {
            return Err(t("mfg.err.face_gone", &[("name", F::S(js::str_of(r.get("name"))))]));
        }
        let f = &model.faces[i as usize];
        match jv::s(f, "type") {
            "plane" => {
                if !model.is_floor(f) {
                    return Err(t("mfg.pick.floor_or_hole", &[]));
                }
                let (z, loops) = model.face_loops(i)?;
                let outer: Vec<&Vec<Value>> = loops.iter().filter(|l| o::loop_area(l) > 0.0).collect();
                let inner: Vec<&Vec<Value>> = loops.iter().filter(|l| o::loop_area(l) < 0.0).collect();
                let mut keep: Vec<Vec<Value>> = Vec::new();
                let mut open = false;
                for l in outer {
                    let lower = sample_side(l, 0.5, -1.0).iter().all(|q| !(model.height_at(q[0], q[1]) > z + model.tol));
                    if lower {
                        open = true;
                    } else {
                        keep.push(l.clone());
                    }
                }
                let islands: Vec<Vec<Value>> = inner
                    .into_iter()
                    .filter(|l| sample_side(l, 0.5, -1.0).iter().any(|q| model.height_at(q[0], q[1]) > z + model.tol))
                    .cloned()
                    .collect();
                let mut loops2: Vec<Vec<Value>> = if open { vec![stock_loop(&model.stock.to_value(), rad + 0.5)] } else { keep };
                loops2.extend(islands);
                out.push(Region {
                    loops: o::orient_region(&loops2),
                    bottom: z,
                    through: false,
                    open,
                    use_: None,
                    what: if open { t("mfg.region.open_face", &[]) } else { t("mfg.region.face", &[]) },
                });
            }
            "cylinder" => {
                let h = model.cylinder_info(i);
                let Some(h) = h.filter(|h| jv::truthy(h.get("hole")) && jv::truthy(h.get("full"))) else {
                    return Err(t("mfg.pick.hole_or_flat", &[]));
                };
                out.push(Region {
                    loops: vec![vec![o::circle(pk(&h, "c"), pn(&h, "r"), true, 0.0)]],
                    bottom: pn(&h, "bottom"),
                    through: jv::is_true(h.get("through")),
                    open: false,
                    use_: None,
                    what: t("mfg.region.hole", &[("d", F::S(fmt(2.0 * pn(&h, "r"))))]),
                });
            }
            _ => return Err(t("mfg.pick.pocket", &[])),
        }
    }
    if !jv::arr(op["geo"].get("edges")).is_empty() {
        let idx = edge_indices(model, op)?;
        match model.edge_loop(&idx, false)? {
            EdgeLoop::Closed { z, loop_ } => out.push(Region {
                loops: o::orient_region(&[loop_]),
                bottom: z,
                through: false,
                open: false,
                use_: None,
                what: t("mfg.region.edges", &[]),
            }),
            EdgeLoop::Open { .. } => return Err(t("mfg.edges.not_closed", &[])),
        }
    }
    Ok(out)
}

fn edge_indices(model: &Model, op: &Value) -> Result<Vec<usize>, String> {
    let mut idx = Vec::new();
    for r in jv::arr(op["geo"].get("edges")) {
        let k = model.edge_index(r);
        if k < 0 {
            return Err(t("mfg.err.edge_gone", &[]));
        }
        idx.push(k as usize);
    }
    Ok(idx)
}

/// `sampleSide(loop, off, side)`.
pub fn sample_side(l: &[Value], off: f64, side: f64) -> Vec<P2> {
    crate::cam_paths::sample_side(l, off, side)
}

/// One outline to follow (`outlineSets`).
#[derive(Clone, Default)]
pub struct OSet {
    pub open: bool,
    pub drawn: bool,
    pub chain: Vec<Value>,
    pub loops: Vec<Vec<Value>>,
    pub side: String,
    pub z: Option<f64>,
    pub bottom: f64,
    pub through: bool,
    pub depth0: f64,
    pub depth: Option<f64>,
    pub use_: Option<String>,
    pub tabs: Option<bool>,
}

/// `outlineSets(op, ctx, sideParam, withHoles)`: outlines to follow, for contour and chamfer.
pub fn outline_sets(op: &Value, ctx: &mut Ctx, side_param: &str, with_holes: bool) -> Result<Vec<OSet>, String> {
    let model = ctx.model.clone();
    let mut out: Vec<OSet> = Vec::new();
    if jv::truthy(op["geo"].get("sketch")) {
        let g = drawn_shapes(op, ctx)?;
        let src = &op["geo"]["sketch"];
        let engrave = g.picked.iter().all(|l| jv::truthy(l.get("open")));
        for l in &g.picked {
            let id = js::str_of(l.get("id"));
            if jv::truthy(l.get("open")) {
                let asked =
                    src.get("side").and_then(|s| s.get(&id)).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or(side_param);
                if asked == "outside" || asked == "inside" {
                    return Err(t("mfg.sk.open_side", &[]));
                }
                let bottom = if engrave { g.face - opt_f(src.get("depth")).unwrap_or(ENGRAVE_DEPTH) } else { g.bottom };
                out.push(OSet {
                    open: true,
                    drawn: true,
                    chain: jv::arr(l.get("prims")).to_vec(),
                    side: "on".into(),
                    z: Some(g.z),
                    bottom,
                    through: !engrave && g.through,
                    depth0: if engrave { g.face - bottom } else { 0.0 },
                    ..Default::default()
                });
                continue;
            }
            let depth = pn(l, "depth");
            let side = match src.get("side").and_then(|s| s.get(&id)).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                Some(s) => s.to_string(),
                None => {
                    if side_param == "auto" {
                        if depth % 2.0 != 0.0 { "inside".to_string() } else { "outside".to_string() }
                    } else {
                        side_param.to_string()
                    }
                }
            };
            let tabs = side == "outside" || (side == "inside" && g.through) || (side == "on" && depth % 2.0 == 0.0);
            out.push(OSet {
                loops: vec![jv::arr(l.get("prims")).to_vec()],
                side,
                z: Some(g.z),
                bottom: g.bottom,
                through: g.through,
                depth: Some(depth),
                use_: src.get("use").and_then(|u| u.get(&id)).and_then(|v| v.as_str()).map(|s| s.to_string()),
                tabs: Some(tabs),
                ..Default::default()
            });
        }
        if !engrave && out.iter().any(|x| x.drawn) && opt_f(src.get("depth")).is_none() {
            ctx.warn(t("mfg.sk.open_mixed", &[]), None);
        }
        out.sort_by(|a, b| {
            let d = b.depth.unwrap_or(f64::INFINITY) - a.depth.unwrap_or(f64::INFINITY);
            if d < 0.0 {
                std::cmp::Ordering::Less
            } else if d > 0.0 {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        return Ok(out);
    }
    let sides = op["geo"].get("sides");
    let mut oi = 0usize;
    let mut own = |oi: &mut usize| {
        let v = jv::arr(sides).get(*oi).and_then(|v| v.as_str()).map(|s| s.to_string());
        *oi += 1;
        v.filter(|s| s == "outside" || s == "inside" || s == "on")
    };
    for r in jv::arr(op["geo"].get("faces")) {
        let i = model.face_index(r);
        if i < 0 {
            return Err(t("mfg.err.face_gone", &[("name", F::S(js::str_of(r.get("name"))))]));
        }
        let f = &model.faces[i as usize];
        match jv::s(f, "type") {
            "plane" => {
                if (pv3(f.get("n"))[2].abs() - 1.0).abs() > 1e-9 {
                    return Err(t("mfg.pick.flat_square", &[]));
                }
                let (z, loops) = model.face_loops(i)?;
                let outer: Vec<Vec<Value>> = loops.iter().filter(|l| o::loop_area(l) > 0.0).cloned().collect();
                let side =
                    own(&mut oi).unwrap_or_else(|| if side_param == "auto" { "outside".to_string() } else { side_param.to_string() });
                let use_loops = if with_holes { loops.clone() } else { outer.clone() };
                if side == "outside" {
                    out.push(OSet {
                        loops: o::orient_region(&use_loops),
                        side,
                        z: Some(z),
                        bottom: model.bottom,
                        through: true,
                        ..Default::default()
                    });
                } else {
                    for l in outer {
                        out.push(OSet { loops: vec![l], side: side.clone(), z: Some(z), bottom: z, through: false, ..Default::default() });
                    }
                }
            }
            "cylinder" => {
                let h = model.cylinder_info(i);
                let Some(h) = h.filter(|h| jv::truthy(h.get("full"))) else { return Err(t("mfg.pick.full_round", &[])) };
                let hole = jv::truthy(h.get("hole"));
                let side = own(&mut oi).unwrap_or_else(|| {
                    if side_param == "auto" {
                        if hole { "inside".to_string() } else { "outside".to_string() }
                    } else {
                        side_param.to_string()
                    }
                });
                let through = if hole { jv::is_true(h.get("through")) } else { (pn(&h, "bottom") - model.bottom).abs() < model.tol };
                out.push(OSet {
                    loops: vec![vec![o::circle(pk(&h, "c"), pn(&h, "r"), true, 0.0)]],
                    side,
                    z: Some(pn(&h, "top")),
                    bottom: pn(&h, "bottom"),
                    through,
                    ..Default::default()
                });
            }
            _ => return Err(t("mfg.pick.outline_kinds", &[])),
        }
    }
    if !jv::arr(op["geo"].get("edges")).is_empty() {
        let idx = edge_indices(&model, op)?;
        match model.edge_loop(&idx, true)? {
            EdgeLoop::Open { z, chain } => {
                let v = jv::arr(sides).get(oi).and_then(|v| v.as_str()).map(|s| s.to_string());
                oi += 1;
                let side = match v {
                    Some(s) if s == "left" || s == "right" || s == "on" => s,
                    _ => {
                        if jv::truthy(op["params"].get("openSide")) {
                            jv::s(&op["params"], "openSide").to_string()
                        } else {
                            "left".to_string()
                        }
                    }
                };
                out.push(OSet {
                    open: true,
                    chain,
                    side,
                    z: Some(z),
                    bottom: z,
                    through: (z - model.bottom).abs() < model.tol,
                    ..Default::default()
                });
            }
            EdgeLoop::Closed { z, loop_ } => {
                let side =
                    own(&mut oi).unwrap_or_else(|| if side_param == "auto" { "outside".to_string() } else { side_param.to_string() });
                let params = &op["params"];
                let off = if opt_f(params.get("bottom")).is_none() {
                    if jv::truthy(params.get("bottomOff")) { pn(params, "bottomOff") } else { 0.0 }
                } else {
                    0.0
                };
                let lowest = opt_f(params.get("bottom")).unwrap_or(z) + off;
                let tabs = side == "outside" || (side == "inside" && lowest <= model.bottom + model.tol);
                out.push(OSet {
                    loops: o::orient_region(&[loop_]),
                    side,
                    z: Some(z),
                    bottom: z,
                    through: (z - model.bottom).abs() < model.tol,
                    tabs: Some(tabs),
                    ..Default::default()
                });
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- face

/// `opFace(op, ctx, P)`: zig-zag over the stock, overhanging its edges, down to the model top.
pub fn op_face(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool_d = pn(&ctx.tool, "d");
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let rr = tool_d / 2.0;
    let h = heights(ctx, &p, None, Some(model.top));
    let s = &model.stock;
    let zs = levels(h.top, h.bottom, pn(&p, "stepdown"))?;
    if zs.is_empty() {
        ctx.warn(t("mfg.face.nothing", &[]), None);
        return Ok(());
    }
    let dir = jv::s(&p, "direction");
    let swap = dir == "y" || (dir == "long" && s.max[1] - s.min[1] > s.max[0] - s.min[0] + 1e-9);
    ctx.info_set("along", Value::String(if swap { "y".into() } else { "x".into() }));
    let (a0, a1) = if swap { (s.min[1], s.max[1]) } else { (s.min[0], s.max[0]) };
    let (b0, b1) = if swap { (s.min[0], s.max[0]) } else { (s.min[1], s.max[1]) };
    let step = pn(&p, "stepover") * tool_d;
    let nf = js::max(1.0, ((b1 - b0) / step - 1e-9).ceil());
    if nf.is_nan() || nf > 5.0e6 {
        return Err("Invalid array length".to_string());
    }
    let n = nf as usize;
    let rows: Vec<f64> = (0..=n).map(|i| b0 + ((b1 - b0) * i as f64) / nf).collect();
    let over = pn(&p, "overhang");
    let xa = a0 - rr - over;
    let xb = a1 + rr + over;
    let at = |u: f64, v: f64, z: f64| if swap { [v, u, z] } else { [u, v, z] };
    if truthy_p(&p, "oneWay") {
        let safe = if h.retract > s.max[2] + 1e-6 { h.retract } else { h.clearance };
        let mut first = true;
        for &z in &zs {
            for &v in &rows {
                let b = at(xa, v, z);
                let e = at(xb, v, z);
                if first {
                    pa.rapid(b[0], b[1], h.clearance);
                    first = false;
                } else {
                    pa.rapid_z(js::max(safe, h.feed));
                    pa.rapid(b[0], b[1], js::max(safe, h.feed));
                }
                pa.rapid_z(h.feed);
                pa.feed_z(z, pn(&sp, "plunge"))?;
                pa.feed(e[0], e[1], z, pn(&sp, "feed"));
            }
        }
        pa.rapid_z(h.clearance);
        ctx.info_set("rows", jv::unum(rows.len()));
        ctx.info_set("levels", jv::unum(zs.len()));
        return Ok(());
    }
    let mut order = rows.clone();
    let mut side = 0.0;
    let s0 = at(xa, order[0], 0.0);
    pa.rapid(s0[0], s0[1], h.clearance);
    pa.rapid_z(h.feed);
    for &z in &zs {
        pa.feed_z(z, pn(&sp, "plunge"))?;
        let m = order.len();
        for (i, &v) in order.iter().enumerate() {
            side = 1.0 - side;
            let e = at(if side != 0.0 { xb } else { xa }, v, z);
            pa.feed(e[0], e[1], z, pn(&sp, "feed"));
            if i + 1 < m {
                let n2 = at(if side != 0.0 { xb } else { xa }, order[i + 1], z);
                pa.feed(n2[0], n2[1], z, pn(&sp, "feed"));
            }
        }
        order.reverse();
    }
    pa.rapid_z(h.clearance);
    ctx.info_set("rows", jv::unum(rows.len()));
    ctx.info_set("levels", jv::unum(zs.len()));
    Ok(())
}

// ---------------------------------------------------------------- pocket

/// `MIN_MIDDLE`: the narrowest middle (mm) worth keeping as a blank, by the material's base.
pub fn min_middle(base: &str) -> f64 {
    match base {
        "steel" | "stainless" => 1.5,
        "brass" | "aluminum" => 2.0,
        "plastic" => 4.0,
        "wood" => 5.0,
        _ => 2.0,
    }
}

fn first_point(tree: &[Value]) -> Option<P2> {
    crate::cam_paths::first_point(&Value::Array(tree.to_vec()))
}

fn nearest_prim(loops: &[Vec<Value>], q: P2) -> Option<Value> {
    crate::cam_paths::nearest_prim_of(loops, q).cloned()
}

/// `rasterLevel(runs, core, z, zFrom, h, region, d0, ctx, P)`: one depth of a back-and-forth pocket.
fn raster_level(
    ctx: &mut Ctx,
    pa: &mut Path,
    runs: &[Vec<crate::cam_2d::Piece>],
    core: &[Vec<Value>],
    z: f64,
    z_from: f64,
    h: &Heights,
    region: &[Vec<Value>],
    d0: f64,
) -> R {
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = ctx.op["params"].clone();
    let td = pn(&tool, "d");
    let ro = crate::cam_paths::relief_opts(&p, td, d0, &loops_val(region));
    let cnt = std::cell::Cell::new(0usize);
    let over = |pa: &mut Path, s: P2| {
        pa.rapid_z(h.retract);
        pa.rapid(s[0], s[1], h.retract);
        pa.rapid_z(z_from + pn(&p, "feedHeight"));
    };
    let mut down = false;
    for run in runs {
        let s = run[0][0];
        let here = pa.pos.map(|q| [q[0], q[1]]);
        if down
            && here.is_some_and(|hh| {
                safe_link(hh, s, region, d0, false) && dist([pa.pos.unwrap_or([0.0; 3])[0], pa.pos.unwrap_or([0.0; 3])[1]], s) <= 2.0 * td
            })
        {
            pa.feed(s[0], s[1], z, pn(&sp, "feed"));
        } else {
            over(pa, s);
            enter_along(pa, ctx, &[o::line(run[0][0], run[0][1])], z, z_from, &p, &sp)?;
        }
        for [a, b] in run {
            pa.feed(a[0], a[1], z, pn(&sp, "feed"));
            pa.feed(b[0], b[1], z, pn(&sp, "feed"));
        }
        down = true;
    }
    let mut todo: Vec<Vec<Value>> = core.to_vec();
    while !todo.is_empty() {
        let mut bi = 0usize;
        let mut best: Option<(Vec<Value>, f64)> = None;
        for (i, l) in todo.iter().enumerate() {
            let from = match pa.pos {
                Some(q) => [q[0], q[1]],
                None => pk(&l[0], "s"),
            };
            if let Some(r) = o::start_nearest(l, from) {
                if best.as_ref().is_none_or(|b| r.1 < b.1) {
                    best = Some(r);
                    bi = i;
                }
            }
        }
        todo.remove(bi);
        let (lp, _) = best.ok_or("Cannot read properties of null (reading 'loop')")?;
        let s = pk(&lp[0], "s");
        let here = pa.pos.map(|q| [q[0], q[1]]);
        if down && here.is_some_and(|hh| safe_link(hh, s, region, d0, false) && dist(hh, s) <= 2.0 * td) {
            pa.feed(s[0], s[1], z, pn(&sp, "feed"));
        } else {
            over(pa, s);
            enter_along(pa, ctx, &lp, z, z_from, &p, &sp)?;
        }
        pa.loop_(&relieved(&lp, ro.as_ref(), true, &cnt), z, pn(&sp, "feed"));
        down = true;
    }
    flush_reliefs(ctx, &cnt);
    pa.rapid_z(h.retract);
    Ok(())
}

fn node_loops(n: &Value) -> Vec<Vec<Value>> {
    loops_of_val(n.get("loops"))
}

struct ClearState {
    down: bool,
}

/// `clearLevel(tree, z, zFrom, h, region, d0, ctx, P)`: cut one depth: every component tree inside-out, with entries and links.
fn clear_level(ctx: &mut Ctx, pa: &mut Path, tree: &[Value], z: f64, z_from: f64, h: &Heights, region: &[Vec<Value>], d0: f64) -> R {
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = ctx.op["params"].clone();
    let td = pn(&tool, "d");
    let ro = crate::cam_paths::relief_opts(&p, td, d0, &loops_val(region));
    let cnt = std::cell::Cell::new(0usize);
    let mut st = ClearState { down: false };
    for root in tree {
        st.down = false;
        cut_node(ctx, pa, root, z, z_from, h, region, d0, &p, &sp, td, ro.as_ref(), &cnt, &mut st)?;
    }
    flush_reliefs(ctx, &cnt);
    pa.rapid_z(h.retract);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn enter_node(
    ctx: &mut Ctx,
    pa: &mut Path,
    node: &Value,
    lp: &[Value],
    z: f64,
    z_from: f64,
    h: &Heights,
    d0: f64,
    p: &Value,
    sp: &Value,
    td: f64,
    ro: Option<&Value>,
    cnt: &std::cell::Cell<usize>,
) -> Result<&'static str, String> {
    let room = pn(node, "d") - d0;
    let mut rho = pn(p, "helixR") * td;
    let entry = jv::s(p, "entry");
    if entry == "helix" && room < rho {
        rho = if room >= 0.1 * td { room } else { 0.0 };
    }
    let start = pk(&lp[0], "s");
    pa.rapid_z(h.retract);
    let pi = std::f64::consts::PI;
    if entry == "helix" && rho > 0.0 {
        pa.rapid(start[0] + rho, start[1], h.retract);
        pa.rapid_z(z_from + pn(p, "feedHeight"));
        pa.feed_z(z_from, pn(sp, "plunge"))?;
        let pitch = 2.0 * pi * rho * js::tan((pn(p, "rampAngle") * pi) / 180.0);
        let halves = js::max(1.0, ((z_from - z) / (pitch / 2.0) - 1e-9).ceil());
        let hn = js::count(halves, 1_000_000);
        let mut zz = z_from;
        for i in 0..hn {
            let zn = z_from - ((z_from - z) * (js::f(i) + 1.0)) / halves;
            pa.prim(&o::arc(start, rho, if i % 2 == 1 { pi } else { 0.0 }, pi, None, None), zz, zn, pn(sp, "ramp"));
            zz = zn;
        }
        pa.loop_(&[o::circle(start, rho, true, if hn % 2 == 1 { pi } else { 0.0 })], z, pn(sp, "feed"));
        pa.feed(start[0], start[1], z, pn(sp, "feed"));
        ctx.info_add("entries", 1.0);
    } else if entry != "plunge" {
        pa.rapid(start[0], start[1], h.retract);
        pa.rapid_z(z_from + pn(p, "feedHeight"));
        pa.feed_z(z_from, pn(sp, "plunge"))?;
        let need = (z_from - z) / js::tan((pn(p, "rampAngle") * pi) / 180.0);
        let l = o::loop_length(lp);
        let turns = (need / l).floor();
        if turns.is_nan() || turns > 5.0e6 {
            return Err("Invalid array length".to_string());
        }
        let mut prims: Vec<Value> = Vec::new();
        for _ in 0..js::count(turns, 5_000_000) {
            prims.extend(lp.iter().cloned());
        }
        let rest = need - turns * l;
        if rest > 1e-9 {
            if let Some(tail) = o::split_at_lengths(lp, &[rest]).into_iter().next() {
                prims.extend(tail);
            }
        }
        pa.ramp(&prims, z_from, z, pn(sp, "ramp"));
        let here = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
        let (l2, _) = o::start_nearest(lp, here).ok_or("Cannot read properties of null (reading 'loop')")?;
        pa.loop_(&if pn(node, "d") - d0 < 1e-9 { relieved(&l2, ro, true, cnt) } else { l2 }, z, pn(sp, "feed"));
        ctx.info_add("entries", 1.0);
        return Ok("ramped");
    } else {
        pa.rapid(start[0], start[1], h.retract);
        pa.rapid_z(z_from + pn(p, "feedHeight"));
        pa.feed_z(z, pn(sp, "plunge"))?;
        ctx.info_add("entries", 1.0);
    }
    Ok("entered")
}

#[allow(clippy::too_many_arguments)]
fn cut_node(
    ctx: &mut Ctx,
    pa: &mut Path,
    node: &Value,
    z: f64,
    z_from: f64,
    h: &Heights,
    region: &[Vec<Value>],
    d0: f64,
    p: &Value,
    sp: &Value,
    td: f64,
    ro: Option<&Value>,
    cnt: &std::cell::Cell<usize>,
    st: &mut ClearState,
) -> R {
    for c in jv::arr(node.get("children")) {
        cut_node(ctx, pa, c, z, z_from, h, region, d0, p, sp, td, ro, cnt, st)?;
    }
    let node_ls = node_loops(node);
    let mut todo = node_ls.clone();
    while !todo.is_empty() {
        let mut bi = 0usize;
        let mut bd = f64::INFINITY;
        let mut bl: Option<Vec<Value>> = None;
        for (i, l) in todo.iter().enumerate() {
            let from = match pa.pos {
                Some(q) => [q[0], q[1]],
                None => pk(&l[0], "s"),
            };
            if let Some((lp, d)) = o::start_nearest(l, from) {
                if d < bd {
                    bd = d;
                    bi = i;
                    bl = Some(lp);
                }
            }
        }
        todo.remove(bi);
        let lp = bl.ok_or("Cannot read properties of null (reading 'loop')")?;
        let start = pk(&lp[0], "s");
        let here = pa.pos.map(|q| [q[0], q[1]]);
        let wall_pass = pn(node, "d") - d0 < 1e-9;
        if st.down
            && here.is_some_and(|hh| {
                safe_link(hh, start, region, d0, false) && (dist(hh, start) <= 2.0 * td + 1e-9 || inside_along(hh, start, &node_ls))
            })
        {
            pa.feed(start[0], start[1], z, pn(sp, "feed"));
            pa.loop_(&if wall_pass { relieved(&lp, ro, true, cnt) } else { lp }, z, pn(sp, "feed"));
        } else {
            let how = enter_node(ctx, pa, node, &lp, z, z_from, h, d0, p, sp, td, ro, cnt)?;
            if how != "ramped" {
                pa.loop_(&if wall_pass { relieved(&lp, ro, true, cnt) } else { lp }, z, pn(sp, "feed"));
            }
        }
        st.down = true;
    }
    Ok(())
}

/// `keepMiddle(reg, h, d0, ctx, P)`: a through pocket that keeps its middle: only the groove along the walls is cut. → false
/// when this region has to be cleared as usual.
fn keep_middle(ctx: &mut Ctx, pa: &mut Path, reg: &Region, h: &Heights, d0: f64) -> Result<bool, String> {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = ctx.op["params"].clone();
    let td = pn(&tool, "d");
    let rr = td / 2.0;
    let what = || F::S(reg.what.clone());
    macro_rules! usual {
        ($key:expr) => {{
            ctx.warn(t($key, &[("what", what())]), None);
            return Ok(false);
        }};
    }
    if !reg.through && !(reg.bottom <= model.bottom + model.tol) {
        usual!("mfg.keep.warn.part_way");
    }
    let mut extra = (pn(&p, "grooveWidth") - 1.0) * td;
    let big = |e: f64, width: f64| !o::offset_region(&reg.loops, d0 + e + rr + width / 2.0, o::TOL).is_empty();
    let mat = material_of(Some(&ctx.setup));
    let base = if jv::truthy(mat.get("base")) { jv::s(&mat, "base").to_string() } else { jv::s(&ctx.setup, "material").to_string() };
    let least = js::max(0.5, if pn(&p, "minMiddle") > 0.0 { pn(&p, "minMiddle") } else { min_middle(&base) });
    if extra > 0.0 && !big(extra, least) {
        extra = 0.0;
    }
    if !big(extra, 0.5) {
        usual!("mfg.keep.warn.none");
    }
    if !big(extra, least) {
        ctx.warn(t("mfg.keep.warn.narrow", &[("what", what()), ("width", F::S(fmt(least)))]), None);
        return Ok(false);
    }
    let core = o::offset_region(&reg.loops, d0 + extra + rr, o::TOL);
    let loops = o::offset_region(&reg.loops, d0, o::TOL);
    let inner = if extra > 1e-9 { o::offset_region(&reg.loops, d0 + extra, o::TOL) } else { Vec::new() };
    let shortest = loops.iter().chain(inner.iter()).fold(f64::INFINITY, |m, l| js::min(m, o::loop_length(l)));
    let mut tabs = pn(&p, "tabs");
    let mut tab_w = pn(&p, "tabWidth");
    if tabs > 0.0 && (tab_w + td) * tabs >= shortest {
        let least2 = js::min(1.0, pn(&p, "tabWidth"));
        while tabs > 2.0 && (least2 + td) * tabs >= shortest {
            tabs -= 1.0;
        }
        if (least2 + td) * tabs >= shortest {
            usual!("mfg.keep.warn.short");
        }
        tab_w = js::max(least2, js::min(pn(&p, "tabWidth"), (0.9 * shortest) / tabs - td));
        ctx.warn(t("mfg.keep.warn.small_tabs", &[("what", what()), ("n", F::N(tabs)), ("width", F::S(fmt(tab_w)))]), None);
    }
    let w = tab_w + td;
    if o::inside(&core, [0.0, 0.0]) {
        ctx.warn(t("mfg.keep.warn.zero", &[("what", what())]), None);
    }
    let bottom = if reg.through || opt_f(p.get("bottom")).is_some() { h.bottom } else { h.bottom - pn(&p, "breakthrough") };
    let step = if pn(&p, "grooveStep") > 0.0 { pn(&p, "grooveStep") } else { pn(&p, "stepdown") };
    let zs = levels(h.top, bottom, step)?;
    let tab_h = pn(&p, "tabHeight") + js::max(0.0, reg.bottom - bottom);
    let tab_top = bottom + tab_h;
    let mut hh = h.clone();
    hh.bottom = bottom;
    let mut centres: Vec<P2> = Vec::new();
    if tabs > 0.0 {
        for l in &loops {
            for k in 0..js::count(tabs, 100_000) {
                centres.push(point_at_share(l, (js::f(k) + 0.5) / tabs));
            }
        }
    }
    let mut pq = p.clone();
    jv::set(&mut pq, "tabWidth", jv::num(tab_w));
    let env = KeepEnv { p: &p, pq: &pq, tool: &tool, sp: &sp, h, centres: &centres, w, extra, tab_w, tab_top, tab_h };
    if !centres.is_empty() {
        let tri_shape = jv::s(&p, "tabShape") == "triangle";
        let reach = if tri_shape { tab_w / 2.0 + 2.0 * rr } else { tab_w / 2.0 + rr };
        let mut entries = Vec::new();
        for c in &centres {
            let mut e = jv::obj(vec![("c", jv::pt2(*c)), ("top", jv::num(tab_top)), ("reach", jv::num(reach))]);
            if tri_shape {
                let all: Vec<&Vec<Value>> = loops.iter().chain(inner.iter()).collect();
                let mut lp = all[0];
                for b in &all {
                    if o::dist_to_loops(*c, &[(*b).clone()], f64::NEG_INFINITY) < o::dist_to_loops(*c, &[lp.clone()], f64::NEG_INFINITY) {
                        lp = b;
                    }
                }
                let tg = tangent_at_arc(lp, arc_of(lp, *c));
                jv::set(&mut e, "t", jv::pt2(tg));
                jv::set(&mut e, "tw", jv::num(tab_w));
                jv::set(&mut e, "base", jv::num(tab_top - pn(&p, "tabHeight")));
                jv::set(&mut e, "peak", jv::num(tab_top));
            }
            entries.push(e);
        }
        let id = js::str_of(ctx.op.get("id"));
        ctx.shared.kept.entry(id).or_default().extend(entries);
    }
    if inner.is_empty() {
        for l in &loops {
            keep_pass(ctx, pa, &env, &model, l, &zs, h.top)?;
        }
    } else {
        for (i, &z) in zs.iter().enumerate() {
            let top = if i > 0 { zs[i - 1] } else { h.top };
            for l in inner.iter().chain(loops.iter()) {
                keep_pass(ctx, pa, &env, &model, l, &[z], top)?;
            }
        }
    }
    if pn(&p, "finish") != 0.0 && truthy_p(&p, "finish") && pn(&p, "leave") > 0.0 {
        for w2 in o::offset_region(&reg.loops, rr, o::TOL) {
            let top = if zs.len() > 1 { zs[zs.len() - 2] } else { h.top };
            keep_pass(ctx, pa, &env, &model, &w2, &[bottom], top)?;
        }
    }
    if !(pn(&p, "tabs") > 0.0) {
        ctx.warn(t("mfg.keep.warn.loose", &[("what", what())]), None);
    }
    if h.top - bottom > pn(&tool, "fluteLen") {
        ctx.warn(
            t("mfg.contour.deep", &[("depth", F::S(fmt(h.top - bottom))), ("flute", F::S(fmt(pn(&tool, "fluteLen"))))]),
            flute_fix(Some(&tool), h.top - bottom),
        );
    }
    let area: f64 = core.iter().fold(0.0, |s, l| s + o::loop_area(l));
    ctx.info_add("kept", area * js::max(0.0, h.top - js::max(reg.bottom, bottom)));
    ctx.info_set("levels", jv::unum(zs.len()));
    let _ = hh;
    Ok(true)
}

struct KeepEnv<'a> {
    p: &'a Value,
    pq: &'a Value,
    tool: &'a Value,
    sp: &'a Value,
    h: &'a Heights,
    centres: &'a [P2],
    w: f64,
    extra: f64,
    tab_w: f64,
    tab_top: f64,
    tab_h: f64,
}

/// One pass of `keepMiddle`: it starts in the widest gap between tabs and ramps in whole laps.
fn keep_pass(ctx: &mut Ctx, pa: &mut Path, e: &KeepEnv, model: &Model, path: &[Value], levels_down: &[f64], z_top: f64) -> R {
    let (p, sp, h) = (e.p, e.sp, e.h);
    let l = o::loop_length(path);
    let slack = 1.5 * (e.extra + pn(p, "leave")) + 0.01;
    let here: Vec<P2> = e.centres.iter().filter(|c| o::dist_to_loops(**c, &[path.to_vec()], f64::NEG_INFINITY) <= slack).copied().collect();
    let zones = zones_of(&here.iter().map(|c| arc_of(path, *c)).collect::<Vec<_>>(), e.w, l);
    let mut gap = 0.0;
    let mut mid = 0.0;
    let mut end = if zones.is_empty() { 0.0 } else { zones.iter().fold(f64::NEG_INFINITY, |m, z| js::max(m, pn(z, "b"))) - l };
    for z in &zones {
        if pn(z, "a") - end > gap {
            gap = pn(z, "a") - end;
            mid = (end + pn(z, "a")) / 2.0;
        }
        end = js::max(end, pn(z, "b"));
    }
    let lp = if !zones.is_empty() {
        o::start_nearest(path, point_at_share(path, (((mid % l) + l) % l) / l))
    } else {
        o::start_nearest(
            path,
            match pa.pos {
                Some(q) => [q[0], q[1]],
                None => [model.stock.min[0], model.stock.min[1]],
            },
        )
    }
    .ok_or("Cannot read properties of null (reading 'loop')")?
    .0;
    let tri = tri_of(e.pq, pn(e.tool, "d"), &lp, if here.is_empty() { None } else { Some(&here) }, 0.0, e.tab_top);
    let zones2 = zones_of(&here.iter().map(|c| arc_of(&lp, *c)).collect::<Vec<_>>(), e.w, l);
    let pieces = tab_pieces(&lp, &zones2);
    let start = pk(&lp[0], "s");
    if pa.pos.is_none() {
        pa.rapid(start[0], start[1], h.clearance);
    }
    pa.rapid_z(h.retract);
    pa.rapid(start[0], start[1], h.retract);
    pa.rapid_z(z_top + pn(p, "feedHeight"));
    pa.feed_z(z_top, pn(sp, "plunge"))?;
    let mut z_from = z_top;
    let zero = std::cell::Cell::new(0usize);
    for &z in levels_down {
        let laps = js::max(1.0, ((z_from - z) / js::tan((pn(p, "rampAngle") * std::f64::consts::PI) / 180.0) / l - 1e-9).ceil());
        let ln = js::count(laps, 100_000);
        let mut acc = 0.0;
        if let Some(tri) = &tri {
            for lap in 0..ln {
                run_tri(
                    pa,
                    &lp,
                    z_from + (z - z_from) * (js::f(lap) / laps),
                    z_from + (z - z_from) * ((js::f(lap) + 1.0) / laps),
                    tri,
                    sp,
                    pn(sp, "ramp"),
                    None,
                    &zero,
                )?;
            }
            run_tri(pa, &lp, z, z, tri, sp, pn(sp, "feed"), None, &zero)?;
            z_from = z;
            continue;
        }
        for _ in 0..ln {
            for pc in &pieces {
                let prims = jv::arr(pc.get("prims"));
                let on_tab = jv::is_true(pc.get("onTab"));
                let za = z_from + (z - z_from) * (acc / (laps * l));
                acc += o::loop_length(prims);
                let zb = z_from + (z - z_from) * (acc / (laps * l));
                if !on_tab || zb >= e.tab_top - 1e-9 {
                    pa.feed_z(za, pn(sp, "plunge"))?;
                    pa.ramp(prims, za, zb, pn(sp, "ramp"));
                } else if za >= e.tab_top - 1e-9 {
                    pa.ramp(prims, za, e.tab_top, pn(sp, "ramp"));
                } else {
                    pa.feed_z(e.tab_top, pn(sp, "plunge"))?;
                    pa.loop_(prims, e.tab_top, pn(sp, "feed"));
                }
            }
        }
        for pc in &pieces {
            let zc = if jv::is_true(pc.get("onTab")) { js::max(z, e.tab_top) } else { z };
            pa.feed_z(zc, pn(sp, "plunge"))?;
            pa.loop_(jv::arr(pc.get("prims")), zc, pn(sp, "feed"));
        }
        z_from = z;
    }
    let _ = e.tab_h;
    pa.rapid_z(h.retract);
    Ok(())
}

/// `opPocket(op, ctx, P)`: offset clearing from the exact region; a detail operation cuts the corners the main bit left.
pub fn op_pocket(op0: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let mut op = op0.clone();
    let mut p = op["params"].clone();
    let mut tool = ctx.tool.clone();
    let rr = pn(&tool, "d") / 2.0;
    if !is_mill(&tool) || jv::s(&tool, "kind") == "chamfer" {
        return Err(t("mfg.pocket.tool", &[]));
    }
    let dt = if jv::truthy(op.get("restOf")) { Some(detail_of(&ctx.study, &op, pn(&tool, "d"))?) } else { None };
    if let Some(d) = &dt {
        op = d.op.clone();
        p = op["params"].clone();
        ctx.op = op.clone();
    }
    let reg_tool = match &dt {
        Some(d) => d.tool.clone(),
        None => tool.clone(),
    };
    let mut regs = pocket_regions(&op, ctx, &reg_tool)?;
    if regs.is_empty() {
        return Err(t("mfg.pocket.pick", &[]));
    }
    if dt.is_some() {
        regs.retain(|r| r.use_.as_deref() != Some("main"));
    } else if has_detail(&ctx.study, &op) {
        regs.retain(|r| r.use_.as_deref() != Some("detail"));
    }
    let s = pn(&p, "stepover") * pn(&tool, "d");
    let sp = ctx.sp.clone();
    let mut first = true;
    for reg in &regs {
        let bottom0 = reg.bottom - if reg.through { pn(&p, "breakthrough") } else { 0.0 };
        let h = heights(ctx, &p, None, Some(bottom0));
        let rough_bottom = h.bottom + pn(&p, "leaveAxial");
        let zs = levels(h.top, rough_bottom, pn(&p, "stepdown"))?;
        if zs.is_empty() {
            ctx.warn(t("cam.adaptive.warn.nothing", &[("what", F::S(reg.what.clone()))]), None);
            continue;
        }
        let d0 = rr + pn(&p, "leave");
        if let Some(dt) = &dt {
            if reg.use_.as_deref() != Some("detail") {
                let rm = pn(&dt.tool, "d") / 2.0;
                let core = o::offset_region(&reg.loops, rm + pn(&p, "leave"), o::TOL);
                let mut lv: Vec<Vec<Vec<Value>>> = Vec::new();
                let mut d = d0;
                while d < rm + pn(&p, "leave") - 1e-9 && lv.len() < 10000 {
                    let ls = o::offset_region(&reg.loops, d, o::TOL);
                    if ls.is_empty() {
                        break;
                    }
                    lv.push(ls);
                    d += s;
                }
                let first_loop = reg.loops.first().cloned().unwrap_or_default();
                let keep = |m: P2| {
                    (core.is_empty() || !o::inside(&core, m))
                        && (!reg.open || o::dist_to_loops(m, &[first_loop.clone()], f64::NEG_INFINITY) > 2.0 * rm)
                };
                let mut runs: Vec<Value> = Vec::new();
                for ls in lv.iter().rev() {
                    runs.extend(crate::cam_2d::beyond(ls, &core, rm - rr, Some(&keep)));
                }
                if runs.is_empty() {
                    continue;
                }
                ctx.info_add("corners", runs.len() as f64);
                let tabs: Vec<Value> = ctx.shared.kept.get(&js::str_of(dt.main.get("id"))).cloned().unwrap_or_default();
                let tab_c = |k: &Value| pk(k, "c");
                let near = |m: P2| tabs.iter().any(|k| dist(m, tab_c(k)) < pn(k, "reach") + rr);
                let discs: Vec<Value> = tabs.iter().map(|k| o::circle(tab_c(k), pn(k, "reach") + rr, true, 0.0)).collect();
                let tri_on = !tabs.is_empty() && jv::truthy(tabs[0].get("t"));
                let tri_tabs: Vec<TriTab> = tabs.iter().map(|k| tri_tab_of(k, pn(k, "reach"))).collect();
                let tabs_top = tabs.first().map_or(f64::NAN, |k| pn(k, "top"));
                let base_runs = runs_of(&runs);
                let at = |z: f64| -> Vec<RunF> {
                    if tabs.is_empty() || z >= tabs_top - 1e-9 {
                        return base_runs.clone();
                    }
                    if tri_on {
                        let tt = tri_tabs.clone();
                        let f: Rc<dyn Fn(P2) -> f64> = Rc::new(move |q| tri_floor(&tt, q, rr));
                        return base_runs.iter().map(|r| RunF { floor: Some(f.clone()), ..r.clone() }).collect();
                    }
                    let mut out = Vec::new();
                    for run in &base_runs {
                        let nn = |m: P2| !near(m);
                        for r in crate::cam_2d::clip_loops(&[run.prims.clone()], &discs, &nn, run.closed) {
                            out.push(runs_of(&[r]).remove(0));
                        }
                        for r in crate::cam_2d::clip_loops(&[run.prims.clone()], &discs, &near, run.closed) {
                            let mut rf = runs_of(&[r]).remove(0);
                            rf.z = Some(tabs_top);
                            out.push(rf);
                        }
                    }
                    out
                };
                cut_runs(pa, ctx, &at, &zs, &h, &p, &sp)?;
                continue;
            }
        }
        if jv::s(&p, "middle") == "keep" && keep_middle(ctx, pa, reg, &h, d0)? {
            first = false;
            continue;
        }
        let tree = offset_tree(&reg.loops, d0, s);
        if tree.is_empty() {
            ctx.warn(t("cam.adaptive.warn.fit", &[("d", F::S(fmt(pn(&tool, "d")))), ("what", F::S(reg.what.clone()))]), None);
            continue;
        }
        let raster = if jv::s(&p, "pattern") == "raster" { Some(raster_passes(&reg.loops, d0, s, pn(&p, "angle"))) } else { None };
        if let Some(r) = &raster {
            ctx.info_add("passes", r.passes);
        }
        ctx.info_add(
            "loops",
            match &raster {
                Some(r) => r.core.len() as f64,
                None => crate::cam_paths::count_loops(&tree) as f64,
            },
        );
        if first {
            let s0 = match &raster {
                Some(r) => match r.runs.first() {
                    Some(run) => run[0][0],
                    None => pk(&r.core[0][0], "s"),
                },
                None => first_point(&tree).ok_or("Cannot read properties of undefined (reading 'loops')")?,
            };
            pa.rapid(s0[0], s0[1], h.clearance);
            first = false;
        }
        let mut z_from = h.top;
        for &z in &zs {
            match &raster {
                Some(r) => raster_level(ctx, pa, &r.runs, &r.core, z, z_from, &h, &reg.loops, d0)?,
                None => clear_level(ctx, pa, &tree, z, z_from, &h, &reg.loops, d0)?,
            }
            z_from = z;
        }
        if truthy_p(&p, "finish") && (pn(&p, "leave") > 0.0 || pn(&p, "leaveAxial") > 0.0) {
            if pn(&p, "leaveAxial") > 0.0 {
                let t2 = offset_tree(&reg.loops, rr, s);
                if !t2.is_empty() && raster.is_some() {
                    let f = raster_passes(&reg.loops, rr, s, pn(&p, "angle"));
                    ctx.info_add("passes", f.passes);
                    raster_level(ctx, pa, &f.runs, &f.core, h.bottom, rough_bottom, &h, &reg.loops, rr)?;
                } else if !t2.is_empty() {
                    clear_level(ctx, pa, &t2, h.bottom, rough_bottom, &h, &reg.loops, rr)?;
                }
            } else {
                let walls = o::offset_region(&reg.loops, rr, o::TOL);
                let ro = crate::cam_paths::relief_opts(&p, pn(&tool, "d"), rr, &loops_val(&reg.loops));
                let cnt = std::cell::Cell::new(0usize);
                for w in &walls {
                    let here = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
                    let (lp, _) = o::start_nearest(w, here).ok_or("Cannot read properties of null (reading 'loop')")?;
                    let start = pk(&lp[0], "s");
                    let t0 = node_loops(&tree[0]);
                    let np = nearest_prim(&t0, start).ok_or("Cannot read properties of null (reading 'k')")?;
                    let near = o::closest_on_prim(start, &np);
                    let np_p = pk(&near, "p");
                    pa.rapid_z(h.retract);
                    pa.rapid(np_p[0], np_p[1], h.retract);
                    pa.rapid_z(h.bottom + pn(&p, "feedHeight"));
                    pa.feed_z(h.bottom, pn(&sp, "plunge"))?;
                    pa.feed(start[0], start[1], h.bottom, pn(&sp, "feed"));
                    pa.loop_(&relieved(&lp, ro.as_ref(), true, &cnt), h.bottom, pn(&sp, "feed"));
                    pa.feed(np_p[0], np_p[1], h.bottom, pn(&sp, "feed"));
                }
                flush_reliefs(ctx, &cnt);
            }
            if h.top - h.bottom > pn(&tool, "fluteLen") {
                ctx.warn(
                    t("mfg.pocket.finish_deep", &[("depth", F::S(fmt(h.top - h.bottom))), ("flute", F::S(fmt(pn(&tool, "fluteLen"))))]),
                    flute_fix(Some(&tool), h.top - h.bottom),
                );
            }
        }
        pa.rapid_z(h.retract);
    }
    if pa.pos.is_some() {
        let z = ctx.end_z(&p);
        pa.rapid_z(z);
    }
    let _ = (&mut tool, model);
    Ok(())
}

fn tri_tab_of(k: &Value, reach: f64) -> TriTab {
    TriTab { c: pk(k, "c"), t: pk(k, "t"), tw: pn(k, "tw"), base: pn(k, "base"), peak: pn(k, "peak"), reach }
}

// ---------------------------------------------------------------- contour: tabs, leads

/// `rememberTabs(ctx, loop, tri)`: where the triangle tabs of an outline are, with the path's direction there.
fn remember_tabs(ctx: &mut Ctx, lp: &[Value], tri: &Tri) {
    let id = js::str_of(ctx.op.get("id"));
    let list = ctx.shared.tabs.entry(id).or_default();
    for &u in &tri.centres {
        let c = point_at_share(lp, u / tri.l);
        if !list.iter().any(|q| dist(pk(q, "c"), c) < 1e-6) {
            list.push(jv::obj(vec![
                ("c", jv::pt2(c)),
                ("t", jv::pt2(tangent_at_arc(lp, u))),
                ("tw", jv::num(tri.tw)),
                ("base", jv::num(tri.base)),
                ("peak", jv::num(tri.peak)),
            ]));
        }
    }
}

/// The spec of tabs a person placed (or by count when a ramp has to know), with the triangle profile when asked.
#[derive(Clone)]
struct Spec {
    pts: Vec<P2>,
    w: f64,
    tri: Option<(f64, f64, f64, f64)>,
}

/// `rampTabs(P, lp, spec, zFrom, z, need, tabTop, sp)`.
fn ramp_tabs(pa: &mut Path, lp: &[Value], spec: &Spec, z_from: f64, z: f64, need: f64, tab_top: f64, sp: &Value) -> R {
    if spec.tri.is_none() {
        let ts = crate::cam_paths::TabSpec { pts: spec.pts.clone(), w: spec.w };
        return Ok(crate::cam_paths::ramp_tabs(pa, lp, &ts, z_from, z, need, tab_top, sp)?);
    }
    let (tw, flat, base, peak) = spec.tri.unwrap_or((0.0, 0.0, 0.0, 0.0));
    let l = o::loop_length(lp);
    let centres: Vec<f64> = spec.pts.iter().map(|c| arc_of(lp, *c)).collect();
    let tri = Tri { centres, l, tw, flat, base, peak };
    let z_at = |u: f64| z_from + (z - z_from) * (u / need);
    let whole = (need / l).floor();
    if whole.is_nan() || whole > 5.0e6 {
        return Err("Invalid array length".to_string());
    }
    let mut laps: Vec<f64> = (0..js::count(whole, 5_000_000)).map(|_| l).collect();
    let rest = need - js::f(laps.len()) * l;
    if rest > 1e-9 {
        laps.push(rest);
    }
    pa.feed_z(js::max(z_from, tri_height(&tri, 0.0)), pn(sp, "plunge"))?;
    let mut acc = 0.0;
    let zero = std::cell::Cell::new(0usize);
    for len in laps {
        let lap: Vec<Value> =
            if len >= l - 1e-9 { lp.to_vec() } else { o::split_at_lengths(lp, &[len]).into_iter().next().unwrap_or_default() };
        run_tri(pa, &lap, z_at(acc), z_at(acc + len), &tri, sp, pn(sp, "ramp"), None, &zero)?;
        acc += len;
    }
    Ok(())
}

/// `cutWithTabs(P, loop, z, set, h, p, tool, sp, ro, ctx, spec)`: one loop at depth z with the tabs left standing.
#[allow(clippy::too_many_arguments)]
fn cut_with_tabs(
    ctx: &mut Ctx,
    pa: &mut Path,
    lp: &[Value],
    z: f64,
    set: &OSet,
    h: &Heights,
    p: &Value,
    sp: &Value,
    ro: Option<&Value>,
    record: bool,
    spec: Option<&Spec>,
) -> R {
    let td = pn(&ctx.tool, "d");
    let tab_top = h.bottom + pn(p, "tabHeight");
    let cnt = std::cell::Cell::new(0usize);
    let feed = pn(sp, "feed");
    let allowed = set.tabs.unwrap_or(set.side == "outside");
    let none = match spec {
        Some(s) => s.pts.is_empty(),
        None => !(pn(p, "tabs") > 0.0),
    };
    let done = |ctx: &mut Ctx, c: &std::cell::Cell<usize>| {
        if record {
            flush_reliefs(ctx, c);
        }
    };
    if none || z >= tab_top - 1e-9 || !allowed {
        pa.loop_(&relieved(lp, ro, true, &cnt), z, feed);
        done(ctx, &cnt);
        return Ok(());
    }
    let pts = spec.map(|s| s.pts.clone());
    if let Some(tri) = tri_of(p, td, lp, pts.as_deref(), pn(p, "tabs"), tab_top) {
        if record {
            remember_tabs(ctx, lp, &tri);
        }
        run_tri(pa, lp, z, z, &tri, sp, feed, ro, &cnt)?;
        done(ctx, &cnt);
        return Ok(());
    }
    let id = js::str_of(ctx.op.get("id"));
    let mut known: Vec<P2> = ctx.shared.tabs.get(&id).map(|v| v.iter().map(|q| pk(q, "c")).collect()).unwrap_or_default();
    let before = known.len();
    let tc = crate::cam_paths::TabCut { bottom: h.bottom, params: p, set_tabs: set.tabs, set_outside: set.side == "outside", tool_d: td };
    let rl = |l: &[Value], closed: bool| relieved(l, ro, closed, &cnt);
    let ts = spec.map(|s| crate::cam_paths::TabSpec { pts: s.pts.clone(), w: s.w });
    crate::cam_paths::cut_with_tabs(pa, lp, z, &tc, sp, &rl, if record { Some(&mut known) } else { None }, ts.as_ref())?;
    if record && known.len() > before {
        let list = ctx.shared.tabs.entry(id).or_default();
        for c in &known[before..] {
            list.push(jv::obj(vec![("c", jv::pt2(*c))]));
        }
    }
    done(ctx, &cnt);
    Ok(())
}

/// A lead pair as the operations hold it: either end may be absent.
type Lead = Option<(Option<Value>, Option<Value>)>;

fn lead_of(v: Option<Value>) -> Lead {
    v.map(|e| {
        let g = |k: &str| e.get(k).filter(|x| !x.is_null()).cloned();
        (g("inn"), g("out"))
    })
}

// ---------------------------------------------------------------- contour: open lines and drawn strokes

/// `contourDrawn(sets, op, ctx, P)`: the open curves and letter strokes of a sketch, on the line.
fn contour_drawn(sets: &[OSet], op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    if sets.is_empty() {
        return Ok(());
    }
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let mut left: Vec<OSet> = sets.to_vec();
    if truthy_p(&p, "leadIn") || truthy_p(&p, "leadOut") {
        ctx.warn_once(t("mfg.lead.on_line", &[]));
    }
    let mut at: Option<P2> = pa.pos.map(|q| [q[0], q[1]]);
    let mut down_at: Option<f64> = None;
    let (mut cut, mut lifts) = (0usize, 0usize);
    while !left.is_empty() {
        let (mut best, mut rev, mut bd) = (0usize, false, f64::INFINITY);
        for (i, s) in left.iter().enumerate() {
            let Some(a0) = at else { continue };
            let a = dist(a0, pk(&s.chain[0], "s"));
            let b = dist(a0, pk(&s.chain[s.chain.len() - 1], "e"));
            if a < bd - 1e-9 {
                bd = a;
                best = i;
                rev = false;
            }
            if b < bd - 1e-9 {
                bd = b;
                best = i;
                rev = true;
            }
        }
        let set = left.remove(best);
        let path = if rev { o::reverse_loop(&set.chain) } else { set.chain.clone() };
        let h = heights(ctx, &p, None, Some(set.bottom - if set.through { pn(&p, "breakthrough") } else { 0.0 }));
        let zs = levels(h.top, h.bottom, pn(&p, "stepdown"))?;
        if zs.is_empty() {
            ctx.warn(t("mfg.contour.nothing", &[]), None);
            continue;
        }
        if h.top - h.bottom > pn(&tool, "fluteLen") {
            ctx.warn(
                t("mfg.contour.deep", &[("depth", F::S(fmt(h.top - h.bottom))), ("flute", F::S(fmt(pn(&tool, "fluteLen"))))]),
                flute_fix(Some(&tool), h.top - h.bottom),
            );
        }
        let s0 = pk(&path[0], "s");
        let end = pk(&path[path.len() - 1], "e");
        let run = zs.len() == 1 && down_at.is_some_and(|d| (d - zs[0]).abs() < 1e-9) && at.is_some_and(|a| dist(a, s0) < 1e-6);
        let mut z_from = h.top;
        for (li, &z) in zs.iter().enumerate() {
            if !(run && li == 0) {
                if pa.pos.is_some() {
                    pa.rapid_z(h.retract);
                } else {
                    pa.rapid(s0[0], s0[1], h.clearance);
                }
                pa.rapid(s0[0], s0[1], h.retract);
                pa.rapid_z(z_from + pn(&p, "feedHeight"));
                pa.feed_z(z, pn(&sp, "plunge"))?;
                lifts += 1;
            }
            pa.loop_(&path, z, pn(&sp, "feed"));
            z_from = z;
        }
        at = Some([end[0], end[1]]);
        down_at = zs.last().copied();
        cut += 1;
        ctx.info_set("levels", jv::unum(zs.len()));
        ctx.info_set("engraveZ", jv::num(down_at.unwrap_or(f64::NAN)));
        if set.depth0 > 0.0 {
            let cur = if jv::truthy(ctx.info.get("engraveDepth")) { pn(&ctx.info, "engraveDepth") } else { 0.0 };
            ctx.info_set("engraveDepth", jv::num(js::max(cur, set.depth0)));
        }
    }
    if pa.pos.is_some() {
        let z = heights(ctx, &p, None, Some(0.0)).retract;
        pa.rapid_z(z);
    }
    ctx.info_set("strokes", jv::unum(cut));
    ctx.info_set("lifts", jv::unum(lifts));
    Ok(())
}

/// `leadKeeper(ctx, set, from, d, insideIs, bottom)` as a closure over the model.
fn keeper<'a>(
    model: &'a Model,
    set: &'a OSet,
    tool_d: f64,
    from: P2,
    d: f64,
    inside_is: Option<bool>,
    bottom: f64,
    chain: &'a [Vec<Value>],
    ins: &'a dyn Fn(P2) -> bool,
    hgt: &'a dyn Fn(f64, f64) -> f64,
) -> Box<dyn Fn(&Value) -> bool + 'a> {
    let loops: &'a [Vec<Value>] = if set.open { chain } else { &set.loops };
    let _ = model;
    crate::cam_paths::lead_keeper(loops, ins, hgt, tool_d, from, d, inside_is, bottom)
}

/// `contourOpen(set, op, ctx, P)`: Contour along an open line of edges, on its left or right, or on the line.
fn contour_open(set: &OSet, op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let rr = pn(&tool, "d") / 2.0;
    let d = if set.side == "on" { 0.0 } else { rr + pn(&p, "leave") };
    let travel = if truthy_p(&p, "reverse") { o::reverse_loop(&set.chain) } else { set.chain.clone() };
    let path: Vec<Value>;
    if d == 0.0 {
        path = travel;
    } else {
        let src = if set.side == "left" { travel.clone() } else { o::reverse_loop(&travel) };
        match o::offset_open(&src, d) {
            Err(e) => {
                ctx.warn(
                    t(if e == "vanishes" { "mfg.open.vanishes" } else { "mfg.open.broken" }, &[("d", F::S(fmt(pn(&tool, "d"))))]),
                    None,
                );
                return Ok(());
            }
            Ok(r) => path = if set.side == "left" { r } else { o::reverse_loop(&r) },
        }
    }
    let h = heights(ctx, &p, None, Some(set.bottom - if set.through { pn(&p, "breakthrough") } else { 0.0 }));
    let zs = levels(h.top, h.bottom, pn(&p, "stepdown"))?;
    if zs.is_empty() {
        ctx.warn(t("mfg.contour.nothing", &[]), None);
        return Ok(());
    }
    if h.top - h.bottom > pn(&tool, "fluteLen") {
        ctx.warn(
            t("mfg.contour.deep", &[("depth", F::S(fmt(h.top - h.bottom))), ("flute", F::S(fmt(pn(&tool, "fluteLen"))))]),
            flute_fix(Some(&tool), h.top - h.bottom),
        );
    }
    let away = if set.side == "left" { 1.0 } else { -1.0 };
    let own = truthy_p(&p, "leadIn") || truthy_p(&p, "leadOut");
    let none = set.side == "on" || truthy_p(&p, "steady") || truthy_p(&p, "ramp");
    if own && none {
        ctx.warn_once(t(if set.side == "on" { "mfg.lead.on_line" } else { "mfg.lead.steady" }, &[]));
    }
    let td = pn(&tool, "d");
    let lead: Lead = if none {
        None
    } else if own {
        let chain_loops = vec![set.chain.clone()];
        let ins = |q: P2| o::inside(&chain_loops, q);
        let hgt = |x: f64, y: f64| model.height_at(x, y);
        let k_in = keeper(&model, set, td, pk(&path[0], "s"), d, None, h.bottom, &chain_loops, &ins, &hgt);
        let k_out = keeper(&model, set, td, pk(&path[path.len() - 1], "e"), d, None, h.bottom, &chain_loops, &ins, &hgt);
        let le = crate::cam_paths::lead_ends(&path, td, &p, &*k_in, &[away], Some(0.0), &*k_out);
        for w in le.warnings {
            ctx.warn_once(w);
        }
        if let Some(v) = le.view {
            ctx.info_push("leadView", v);
        }
        lead_of(le.ends)
    } else {
        match lead_open(&path, pn(&p, "lead") * td, away) {
            Some((a, b)) => {
                ctx.info_add("leads", 1.0);
                Some((Some(a), Some(b)))
            }
            None => None,
        }
    };
    let inn = lead.as_ref().and_then(|l| l.0.clone());
    let s0 = match &inn {
        Some(i) => pk(i, "s"),
        None => pk(&path[0], "s"),
    };
    let l = o::loop_length(&path);
    ctx.info_push(
        "openPaths",
        jv::obj(vec![
            ("side", Value::String(set.side.clone())),
            ("length", jv::num(js::fixed_num(l, 3))),
            ("from", jv::nums(&s0.map(|v| js::fixed_num(v, 4)))),
            ("to", jv::nums(&pk(&path[path.len() - 1], "e").map(|v| js::fixed_num(v, 4)))),
        ]),
    );
    if pa.pos.is_none() {
        pa.rapid(s0[0], s0[1], h.clearance);
    }
    pa.rapid_z(h.retract);
    pa.rapid(s0[0], s0[1], h.retract);
    if truthy_p(&p, "steady") {
        let z_end = zs[zs.len() - 1];
        let drop = js::min(pn(&p, "stepdown"), l * js::tan((pn(&p, "rampAngle") * std::f64::consts::PI) / 180.0));
        let mut n = js::max(1.0, ((h.top - z_end) / js::max(drop, 1e-9) - 1e-9).ceil());
        n += n % 2.0;
        let back = o::reverse_loop(&path);
        pa.rapid_z(h.top + pn(&p, "feedHeight"));
        pa.feed_z(h.top, pn(&sp, "plunge"))?;
        let mut run = Vec::new();
        for i in 0..js::count(n, 100_000) {
            run.extend(if i % 2 == 1 { back.clone() } else { path.clone() });
        }
        pa.ramp(&run, h.top, z_end, pn(&sp, "ramp"));
        pa.loop_(&path, z_end, pn(&sp, "feed"));
        ctx.info_set("steadyTurns", jv::num(n));
    } else {
        let mut z_from = h.top;
        for (li, &z) in zs.iter().enumerate() {
            if li > 0 {
                pa.rapid_z(h.retract);
                pa.rapid(s0[0], s0[1], h.retract);
            }
            pa.rapid_z(z_from + pn(&p, "feedHeight"));
            if truthy_p(&p, "ramp") {
                enter_along(pa, ctx, &path, z, z_from, &p, &sp)?;
            } else {
                pa.feed_z(z, pn(&sp, "plunge"))?;
            }
            if let Some(i) = &inn {
                pa.prim(i, z, z, pn(&sp, "feed"));
            }
            pa.loop_(&path, z, pn(&sp, "feed"));
            if let Some(Some(out)) = lead.as_ref().map(|l| l.1.clone()) {
                pa.prim(&out, z, z, pn(&sp, "feed"));
            }
            z_from = z;
        }
    }
    pa.rapid_z(h.retract);
    ctx.info_set("levels", jv::unum(zs.len()));
    Ok(())
}

/// `contourCorners(set, dt, ctx, P)`: the detail bit round one outline: only where the main bit's pass stayed too far from the line.
fn contour_corners(set: &OSet, dt: &crate::cam_ops::Detail, ctx: &mut Ctx, pa: &mut Path) -> R {
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = ctx.op["params"].clone();
    let rr = pn(&tool, "d") / 2.0;
    let rm = pn(&dt.tool, "d") / 2.0;
    if set.side == "on" {
        return Ok(());
    }
    let grow = set.side == "outside";
    let leave = pn(&p, "leave");
    let main = o::offset_region(&set.loops, if grow { -(rm + leave) } else { rm + leave }, o::TOL);
    let mut paths = o::offset_region(&set.loops, if grow { -(rr + leave) } else { rr + leave }, o::TOL);
    if grow == truthy_p(&p, "climb") {
        paths = paths.iter().map(|l| o::reverse_loop(l)).collect();
    }
    let runs_v = crate::cam_2d::beyond(&paths, &main, rm - rr, None);
    if runs_v.is_empty() {
        return Ok(());
    }
    let opv = ctx.op.clone();
    let h = heights(ctx, &p, None, Some(set.bottom - if set.through { pn(&p, "breakthrough") } else { 0.0 }));
    let _ = opv;
    let zs = levels(h.top, h.bottom, pn(&p, "stepdown"))?;
    if zs.is_empty() {
        return Ok(());
    }
    ctx.info_add("corners", runs_v.len() as f64);
    ctx.info_set("levels", jv::unum(zs.len()));
    let tabs: Vec<Value> = ctx.shared.tabs.get(&js::str_of(dt.main.get("id"))).cloned().unwrap_or_default();
    let reach = pn(&p, "tabWidth") / 2.0 + rm + rr;
    let tab_top = h.bottom + pn(&p, "tabHeight");
    let discs: Vec<Value> = tabs.iter().map(|c| o::circle(pk(c, "c"), reach, true, 0.0)).collect();
    let near = |m: P2| tabs.iter().any(|c| dist(m, pk(c, "c")) < reach);
    let tri: Vec<TriTab> = if jv::s(&p, "tabShape") == "triangle" {
        tabs.iter().filter(|c| jv::truthy(c.get("t"))).map(|c| tri_tab_of(c, reach + rr)).collect()
    } else {
        Vec::new()
    };
    let base = runs_of(&runs_v);
    let at = |z: f64| -> Vec<RunF> {
        if discs.is_empty() || z >= tab_top - 1e-9 {
            return base.clone();
        }
        if !tri.is_empty() {
            let tt = tri.clone();
            let f: Rc<dyn Fn(P2) -> f64> = Rc::new(move |q| tri_floor(&tt, q, rr));
            return base.iter().map(|r| RunF { floor: Some(f.clone()), ..r.clone() }).collect();
        }
        let mut out = Vec::new();
        for run in &base {
            let nn = |m: P2| !near(m);
            for r in crate::cam_2d::clip_loops(&[run.prims.clone()], &discs, &nn, run.closed) {
                out.push(runs_of(&[r]).remove(0));
            }
            for r in crate::cam_2d::clip_loops(&[run.prims.clone()], &discs, &near, run.closed) {
                let mut rf = runs_of(&[r]).remove(0);
                rf.z = Some(tab_top);
                out.push(rf);
            }
        }
        out
    };
    cut_runs(pa, ctx, &at, &zs, &h, &p, &sp)
}

// ---------------------------------------------------------------- contour

/// `opContour(op, ctx, P)`: the exact outline offset by r + leave, climb by default, leads, tabs, multiple depths.
pub fn op_contour(op0: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let td = pn(&tool, "d");
    let rr = td / 2.0;
    let mut op = op0.clone();
    let mut p = op["params"].clone();
    if !is_mill(&tool) {
        return Err(t("mfg.contour.tool", &[]));
    }
    let dt = if jv::truthy(op.get("restOf")) { Some(detail_of(&ctx.study, &op, td)?) } else { None };
    if let Some(d) = &dt {
        op = d.op.clone();
        p = op["params"].clone();
        ctx.op = op.clone();
    }
    let mut sets = outline_sets(&op, ctx, &js::str_of(p.get("side")), truthy_p(&p, "holes"))?;
    if sets.is_empty() {
        return Err(t("mfg.contour.pick", &[]));
    }
    if dt.is_some() {
        sets.retain(|x| x.use_.as_deref() != Some("main"));
    } else if has_detail(&ctx.study, &op) {
        sets.retain(|x| x.use_.as_deref() != Some("detail"));
    }
    let mut path_no: f64 = 0.0;
    let outlines: Vec<Value> = sets
        .iter()
        .map(|x| {
            let len = if x.open {
                o::loop_length(&x.chain)
            } else {
                x.loops.iter().fold(f64::NEG_INFINITY, |m, l| js::max(m, o::loop_length(l)))
            };
            jv::obj(vec![
                ("open", Value::Bool(x.open)),
                ("length", jv::num(js::fixed_num(len, 3))),
                ("side", Value::String(x.side.clone())),
            ])
        })
        .collect();
    ctx.info_set("outlines", Value::Array(outlines));
    let drawn: Vec<OSet> = sets.iter().filter(|x| x.drawn).cloned().collect();
    contour_drawn(&drawn, &op, ctx, pa)?;
    let sp0 = ctx.sp.clone();
    for set in &sets {
        if set.drawn {
            continue;
        }
        if set.open {
            contour_open(set, &op, ctx, pa)?;
            continue;
        }
        let on_line = set.side == "on";
        let d = if on_line { 0.0 } else { rr + pn(&p, "leave") };
        let grow = set.side == "outside";
        if let Some(dt) = &dt {
            if set.use_.as_deref() != Some("detail") {
                contour_corners(set, dt, ctx, pa)?;
                continue;
            }
        }
        let mut paths = o::offset_region(&set.loops, if grow { -d } else { d }, o::TOL);
        if paths.is_empty() {
            ctx.warn(t("mfg.contour.fit", &[("d", F::S(fmt(td)))]), None);
            continue;
        }
        let raw_paths = paths.clone();
        let climb = truthy_p(&p, "climb");
        if grow == climb {
            paths = paths.iter().map(|l| o::reverse_loop(l)).collect();
        }
        let bottom0 = set.bottom - if set.through { pn(&p, "breakthrough") } else { 0.0 };
        let h = heights(ctx, &p, None, Some(bottom0));
        let zs = levels(h.top, h.bottom, pn(&p, "stepdown"))?;
        if zs.is_empty() {
            ctx.warn(t("mfg.contour.nothing", &[]), None);
            continue;
        }
        let ro = if on_line { None } else { crate::cam_paths::relief_opts(&p, td, d, &loops_val(&set.loops)) };
        let fin = if !on_line && pn(&p, "finish") > 0.0 { pn(&p, "finish") } else { 0.0 };
        let mut rough: Option<Vec<Vec<Value>>> = None;
        let mut raw_rough: Option<Vec<Vec<Value>>> = None;
        if fin > 0.0 {
            let rr2 = o::offset_region(&set.loops, if grow { -(d + fin) } else { d + fin }, o::TOL);
            if rr2.len() != paths.len() {
                ctx.warn(t("mfg.contour.finish_fit", &[("amount", F::S(fmt(fin)))]), None);
            } else {
                rough = Some(if grow == climb { rr2.iter().map(|l| o::reverse_loop(l)).collect() } else { rr2.clone() });
                raw_rough = Some(rr2);
            }
        }
        let tri_shape = jv::s(&p, "tabShape") == "triangle";
        if !on_line {
            let mut cv = jv::obj(vec![
                ("grow", Value::Bool(grow)),
                ("inside", Value::Bool(!grow)),
                ("z", jv::nums(&[h.bottom, set.z.unwrap_or(h.top)])),
                ("tabTop", jv::num(h.bottom + pn(&p, "tabHeight"))),
                ("tabW", jv::num(pn(&p, "tabWidth"))),
                ("tabH", jv::num(pn(&p, "tabHeight"))),
            ]);
            if tri_shape {
                jv::set(&mut cv, "tri", Value::Bool(true));
            }
            jv::set(&mut cv, "R", jv::num(rr));
            jv::set(&mut cv, "outline", Value::Array(set.loops.iter().map(|l| pts_view(l)).collect()));
            jv::set(
                &mut cv,
                "channel",
                Value::Array(
                    o::offset_region(&set.loops, if grow { -(d + rr) } else { d + rr }, o::TOL).iter().map(|l| pts_view(l)).collect(),
                ),
            );
            ctx.info_push("cutView", cv);
        }
        let hand: Option<Vec<Value>> = match p.get("tabAt").and_then(|a| a.as_array()) {
            Some(a) if !a.is_empty() => Some(a.clone()),
            _ => None,
        };
        let tabs_on = set.tabs.unwrap_or(set.side == "outside") && (hand.is_some() || pn(&p, "tabs") > 0.0);
        let w_tab = pn(&p, "tabWidth") + td;
        if h.top - h.bottom > pn(&tool, "fluteLen") {
            ctx.warn(
                t("mfg.contour.deep", &[("depth", F::S(fmt(h.top - h.bottom))), ("flute", F::S(fmt(pn(&tool, "fluteLen"))))]),
                flute_fix(Some(&tool), h.top - h.bottom),
            );
        }
        for (pi0, path0) in paths.iter().enumerate() {
            let pi = path_no;
            path_no += 1.0;
            let raw = &raw_paths[pi0];
            let picked =
                jv::arr(p.get("startAt")).iter().find(|e| jv::arr(Some(e)).first().and_then(|x| jv::as_num(Some(x))) == Some(pi)).cloned();
            let start_pt: Option<P2> =
                picked.as_ref().map(|e| point_at_share(raw, jv::as_num(jv::arr(Some(e)).get(1)).unwrap_or(f64::NAN)));
            let mut shares: Option<Vec<f64>> = None;
            if tabs_on {
                if let Some(hand) = &hand {
                    let mut sh_list: Vec<f64> = Vec::new();
                    let mine: Vec<f64> = hand
                        .iter()
                        .filter(|e| jv::arr(Some(e)).first().and_then(|x| jv::as_num(Some(x))) == Some(pi))
                        .map(|e| jv::as_num(jv::arr(Some(e)).get(1)).unwrap_or(f64::NAN))
                        .collect();
                    let mut view = Vec::new();
                    for sh in mine {
                        let why = check_tab(raw, sh, w_tab, &sh_list);
                        if why.is_none() {
                            sh_list.push(sh);
                        }
                        view.push((sh, why));
                    }
                    for (s, why) in &view {
                        if let Some(w) = why {
                            ctx.warn(t(&format!("mfg.tab.refused.{w}"), &[("at", F::S(fmt(s * 100.0)))]), None);
                        }
                    }
                    let cv =
                        if on_line { -1.0 } else { js::f(ctx.info.get("cutView").and_then(|a| a.as_array()).map_or(0, |a| a.len())) - 1.0 };
                    ctx.info_push(
                        "tabView",
                        jv::obj(vec![
                            ("i", jv::num(pi)),
                            ("cv", jv::num(cv)),
                            ("w", jv::num(w_tab)),
                            ("L", jv::num(o::loop_length(raw))),
                            (
                                "corners",
                                Value::Array(
                                    corner_spans(raw, 30.0)
                                        .iter()
                                        .map(|c| jv::nums(&[js::fixed_num(c[0], 4), js::fixed_num(c[1], 4)]))
                                        .collect(),
                                ),
                            ),
                            (
                                "tabs",
                                Value::Array(
                                    view.iter()
                                        .map(|(s, why)| {
                                            jv::obj(vec![
                                                ("s", jv::num(*s)),
                                                ("why", why.map_or(Value::Null, |w| Value::String(w.to_string()))),
                                            ])
                                        })
                                        .collect(),
                                ),
                            ),
                            ("pts", pts_view(raw)),
                        ]),
                    );
                    shares = Some(sh_list);
                }
            }
            let env = PassEnv {
                set,
                h: &h,
                p: &p,
                on_line,
                grow,
                d,
                start_pt,
                tabs_on,
                w_tab,
                picked: picked.as_ref(),
                raw,
                pi,
                shares: shares.as_deref(),
                op_id: js::str_of(op.get("id")),
            };
            let _ = &model;
            if let Some(rough) = &rough {
                let rr_raw = raw_rough.as_ref().map(|r| r[pi0].clone()).unwrap_or_default();
                contour_pass(ctx, pa, &env, &rough[pi0], &zs, &sp0, &rr_raw, None, false, false, d + fin)?;
                let fsp = if pn(&p, "finishFeed") > 0.0 {
                    let mut s2 = sp0.clone();
                    jv::set(&mut s2, "feed", jv::num(pn(&p, "finishFeed")));
                    s2
                } else {
                    sp0.clone()
                };
                contour_pass(ctx, pa, &env, path0, &[h.bottom], &fsp, raw, ro.as_ref(), true, true, d)?;
            } else {
                contour_pass(ctx, pa, &env, path0, &zs, &sp0, raw, ro.as_ref(), false, true, d)?;
            }
        }
        ctx.info_set("levels", jv::unum(zs.len()));
    }
    if jv::arr(p.get("startAt")).iter().any(|e| jv::arr(Some(e)).first().and_then(|x| jv::as_num(Some(x))).is_some_and(|i| i >= path_no)) {
        ctx.warn(t("mfg.start.gone", &[]), None);
    }
    if pa.pos.is_some() {
        let z = ctx.end_z(&p);
        pa.rapid_z(z);
    }
    Ok(())
}

struct PassEnv<'a> {
    set: &'a OSet,
    h: &'a Heights,
    p: &'a Value,
    on_line: bool,
    grow: bool,
    d: f64,
    start_pt: Option<P2>,
    tabs_on: bool,
    w_tab: f64,
    picked: Option<&'a Value>,
    raw: &'a [Value],
    pi: f64,
    shares: Option<&'a [f64]>,
    op_id: String,
}

/// The `pass(path, zsL, spd, rawX, roX, isFinish, record, dWall)` closure of `opContour`.
#[allow(clippy::too_many_arguments)]
fn contour_pass(
    ctx: &mut Ctx,
    pa: &mut Path,
    e: &PassEnv,
    path: &[Value],
    zs_l: &[f64],
    spd: &Value,
    raw_x: &[Value],
    ro_x: Option<&Value>,
    is_finish: bool,
    record: bool,
    d_wall: f64,
) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let td = pn(&tool, "d");
    let (p, h, set) = (e.p, e.h, e.set);
    let hgt = |x: f64, y: f64| model.height_at(x, y);
    let ins = |q: P2| o::inside(&set.loops, q);
    let no_chain: Vec<Vec<Value>> = Vec::new();
    let from0 = match (e.start_pt, pa.pos) {
        (Some(s), _) => s,
        (None, Some(q)) => [q[0], q[1]],
        (None, None) => [model.stock.min[0], model.stock.min[1]],
    };
    let (mut lp, _) = o::start_nearest(path, from0).ok_or("Cannot read properties of null (reading 'loop')")?;
    let d = e.d;
    let grow = e.grow;
    let air = |q: P2| o::inside(&set.loops, q) == !grow && o::dist_to_loops(q, &set.loops, d - 1e-6) >= d - 1e-6;
    let steady_on = truthy_p(p, "steady") && !is_finish;
    let chosen = new_lead(p);
    let keeper_of = |l: &[Value]| keeper(&model, set, td, pk(&l[0], "s"), d_wall, Some(!grow), h.bottom, &no_chain, &ins, &hgt);
    if chosen && e.start_pt.is_none() && !e.on_line && !steady_on {
        let fits = crate::cam_paths::leads_fit(&lp, td, p, &*keeper_of(&lp), &[1.0, -1.0]);
        if !fits {
            let mut long = &path[0];
            for b in &path[1..] {
                if o::length_of(b) > o::length_of(long) + 1e-9 {
                    long = b;
                }
            }
            let (alt, _) = o::start_nearest(path, o::point_at(long, 0.5)).ok_or("Cannot read properties of null (reading 'loop')")?;
            if crate::cam_paths::leads_fit(&alt, td, p, &*keeper_of(&alt), &[1.0, -1.0]) {
                lp = alt;
            }
        }
    }
    let keep = if chosen { Some(keeper_of(&lp)) } else { None };
    let lead: Lead = if e.on_line || steady_on {
        None
    } else if chosen {
        let k = keep.as_ref().ok_or("keeper")?;
        let le = crate::cam_paths::lead_ends(&lp, td, p, &**k, &[1.0, -1.0], if record { Some(e.pi) } else { None }, &**k);
        for w in le.warnings {
            ctx.warn_once(w);
        }
        if let Some(v) = le.view {
            ctx.info_push("leadView", v);
        }
        lead_of(le.ends)
    } else {
        lead_arcs(&lp, pn(p, "lead") * td, &air).map(|(a, b)| (Some(a), Some(b)))
    };
    if chosen && (e.on_line || steady_on) && (truthy_p(p, "leadIn") || truthy_p(p, "leadOut")) {
        ctx.warn_once(t(if e.on_line { "mfg.lead.on_line" } else { "mfg.lead.steady" }, &[]));
    }
    let ramps = (truthy_p(p, "ramp") || truthy_p(p, "steady")) && !is_finish;
    let lead_in = lead.as_ref().and_then(|l| l.0.clone());
    let lead_out = lead.as_ref().and_then(|l| l.1.clone());
    let start = match &lead_in {
        Some(i) => pk(i, "s"),
        None => pk(&lp[0], "s"),
    };
    let tab_height = pn(p, "tabHeight");
    let shares_pts: Option<Vec<P2>> = e.shares.map(|s| s.iter().map(|sh| point_at_share(raw_x, *sh)).collect());
    let start_z = |z: f64| -> f64 {
        if !e.tabs_on || z >= h.bottom + tab_height - 1e-9 {
            return z;
        }
        match tri_of(p, td, &lp, shares_pts.as_deref(), pn(p, "tabs"), h.bottom + tab_height) {
            Some(tri) => js::max(z, tri_height(&tri, 0.0)),
            None => z,
        }
    };
    if record {
        let s = match e.picked {
            Some(pk_) => jv::as_num(jv::arr(Some(pk_)).get(1)).unwrap_or(f64::NAN),
            None => share_of_point(e.raw, pk(&lp[0], "s")),
        };
        ctx.info_push(
            "startView",
            jv::obj(vec![
                ("i", jv::num(e.pi)),
                ("s", jv::num(s)),
                ("picked", Value::Bool(e.picked.is_some())),
                ("at", jv::nums(&pk(&lp[0], "s").map(|v| js::fixed_num(v, 4)))),
                ("pts", pts_view(e.raw)),
            ]),
        );
    }
    if pa.pos.is_none() {
        pa.rapid(start[0], start[1], h.clearance);
    }
    pa.rapid_z(h.retract);
    pa.rapid(start[0], start[1], h.retract);
    let mut z_from = if is_finish { zs_l[0] } else { h.top };
    let mut spec: Option<Spec> = None;
    if e.tabs_on && e.shares.is_some() {
        spec = Some(Spec { pts: e.shares.unwrap_or(&[]).iter().map(|sh| point_at_share(raw_x, *sh)).collect(), w: e.w_tab, tri: None });
    } else if e.tabs_on && ramps && lead.is_none() && e.w_tab * pn(p, "tabs") < o::loop_length(&lp) {
        let n = pn(p, "tabs");
        spec = Some(Spec {
            pts: (0..js::count(n, 100_000)).map(|k| point_at_share(&lp, (js::f(k) + 0.5) / n)).collect(),
            w: e.w_tab,
            tri: None,
        });
    }
    if let Some(s) = &mut spec {
        if jv::s(p, "tabShape") == "triangle" {
            s.tri = Some((pn(p, "tabWidth"), td, h.bottom, h.bottom + tab_height));
        }
    }
    if record && e.tabs_on && e.shares.is_none() {
        let l = o::loop_length(&lp);
        let n = pn(p, "tabs");
        if e.w_tab * n < l {
            let cv = if e.on_line { -1.0 } else { js::f(ctx.info.get("cutView").and_then(|a| a.as_array()).map_or(0, |a| a.len())) - 1.0 };
            let tabs: Vec<Value> = (0..js::count(n, 100_000))
                .map(|k| {
                    jv::obj(vec![("s", jv::num(share_of_point(e.raw, point_at_share(&lp, (js::f(k) + 0.5) / n)))), ("why", Value::Null)])
                })
                .collect();
            ctx.info_push(
                "tabView",
                jv::obj(vec![
                    ("i", jv::num(e.pi)),
                    ("cv", jv::num(cv)),
                    ("w", jv::num(e.w_tab)),
                    ("L", jv::num(o::loop_length(e.raw))),
                    (
                        "corners",
                        Value::Array(
                            corner_spans(e.raw, 30.0).iter().map(|c| jv::nums(&[js::fixed_num(c[0], 4), js::fixed_num(c[1], 4)])).collect(),
                        ),
                    ),
                    ("tabs", Value::Array(tabs)),
                    ("pts", pts_view(e.raw)),
                ]),
            );
        }
    }
    let tab_top = h.bottom + tab_height;
    let plunge = pn(spd, "plunge");
    if steady_on {
        let l = o::loop_length(&lp);
        let z_end = zs_l[zs_l.len() - 1];
        pa.rapid_z(z_from + pn(p, "feedHeight"));
        let drop = js::min(pn(p, "stepdown"), l * js::tan((pn(p, "rampAngle") * std::f64::consts::PI) / 180.0));
        let turns = js::max(1.0, ((z_from - z_end) / js::max(drop, 1e-9) - 1e-9).ceil());
        pa.feed_z(z_from, plunge)?;
        let cnt = std::cell::Cell::new(0usize);
        if spec.as_ref().is_some_and(|s| !s.pts.is_empty()) && z_end < tab_top - 1e-9 {
            ramp_tabs(pa, &lp, spec.as_ref().ok_or("spec")?, z_from, z_end, turns * l, tab_top, spd)?;
            let here = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
            let (l2, _) = o::start_nearest(&lp, here).ok_or("Cannot read properties of null (reading 'loop')")?;
            cut_with_tabs(ctx, pa, &l2, z_end, set, h, p, spd, ro_x, record, spec.as_ref())?;
        } else {
            let mut run = Vec::new();
            for _ in 0..js::count(turns, 100_000) {
                run.extend(lp.iter().cloned());
            }
            pa.ramp(&run, z_from, z_end, pn(spd, "ramp"));
            pa.loop_(&relieved(&lp, ro_x, true, &cnt), z_end, pn(spd, "feed"));
            flush_reliefs(ctx, &cnt);
        }
        ctx.info_set("steadyTurns", jv::num(turns));
        pa.rapid_z(h.retract);
        return Ok(());
    }
    let n_l = zs_l.len();
    for (li, &z) in zs_l.iter().enumerate() {
        if li == 0 || (lead.is_none() && !ramps) {
            if li > 0 {
                pa.rapid_z(h.retract);
                pa.rapid(start[0], start[1], h.retract);
            }
            pa.rapid_z(z_from + pn(p, "feedHeight"));
        }
        if ramps && lead.is_none() {
            let here = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
            let (lp2, _) = o::start_nearest(&lp, here).ok_or("Cannot read properties of null (reading 'loop')")?;
            let need = (z_from - z) / js::tan((pn(p, "rampAngle") * std::f64::consts::PI) / 180.0);
            let l = o::loop_length(&lp2);
            if spec.as_ref().is_some_and(|s| !s.pts.is_empty()) && z < tab_top - 1e-9 {
                ramp_tabs(pa, &lp2, spec.as_ref().ok_or("spec")?, z_from, z, need, tab_top, spd)?;
                let here2 = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
                let (l3, _) = o::start_nearest(&lp2, here2).ok_or("Cannot read properties of null (reading 'loop')")?;
                cut_with_tabs(ctx, pa, &l3, z, set, h, p, spd, ro_x, record, spec.as_ref())?;
            } else {
                let mut prims: Vec<Value> = Vec::new();
                let whole = (need / l).floor();
                for _ in 0..js::count(whole, 5_000_000) {
                    prims.extend(lp2.iter().cloned());
                }
                let rest = need - whole * l;
                if rest > 1e-9 {
                    if let Some(tail) = o::split_at_lengths(&lp2, &[rest]).into_iter().next() {
                        prims.extend(tail);
                    }
                }
                pa.feed_z(z_from, plunge)?;
                pa.ramp(&prims, z_from, z, pn(spd, "ramp"));
                let here2 = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
                let (l3, _) = o::start_nearest(&lp2, here2).ok_or("Cannot read properties of null (reading 'loop')")?;
                let cnt = std::cell::Cell::new(0usize);
                pa.loop_(&relieved(&l3, ro_x, true, &cnt), z, pn(spd, "feed"));
                flush_reliefs(ctx, &cnt);
            }
        } else {
            pa.feed_z(start_z(z), plunge)?;
            if let Some(i) = &lead_in {
                pa.prim(i, start_z(z), start_z(z), pn(spd, "feed"));
            }
            cut_with_tabs(ctx, pa, &lp, z, set, h, p, spd, ro_x, record, if e.shares.is_some() { spec.as_ref() } else { None })?;
            if lead.is_some() {
                if let Some(out) = &lead_out {
                    pa.prim(out, start_z(z), start_z(z), pn(spd, "feed"));
                }
                if li + 1 < n_l {
                    let cur = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
                    let clear_back = dist(cur, start) < 1e-9
                        || match &keep {
                            Some(k) => k(&o::line(cur, start)),
                            None => safe_air_line(cur, start, &air),
                        };
                    if clear_back {
                        pa.feed(start[0], start[1], z, pn(spd, "feed"));
                    } else {
                        pa.rapid_z(h.retract);
                        pa.rapid(start[0], start[1], h.retract);
                        pa.rapid_z(z + pn(p, "feedHeight"));
                    }
                }
            }
        }
        z_from = z;
    }
    pa.rapid_z(h.retract);
    let _ = e.op_id.len();
    Ok(())
}

// ---------------------------------------------------------------- drill

/// `pinHoleList(ctx)`: the pin holes of a two-sided job as drill holes.
fn pin_holes_of(ctx: &Ctx, tool: &Value) -> Result<Vec<Value>, String> {
    let main = ctx.main_model.clone();
    crate::cam_ops::pin_hole_list(&ctx.study, &ctx.setup["sides"], &main.as_value(), tool, &|x, y| main.height_at(x, y))
}

/// `drillList(op, ctx)` with the tool the list is made for (the context's own, or an earlier operation's).
pub fn drill_list_of(op: &Value, ctx: &Ctx, tool: &Value) -> Result<Vec<Value>, String> {
    let model = ctx.model.clone();
    let fi = |r: &Value| model.face_index(r);
    let ci = |i: i64| model.cylinder_info(i);
    let hs = || model.holes();
    let dm = crate::cam_ops::DrillModel { face_index: &fi, cylinder_info: &ci, holes: &hs };
    crate::cam_ops::drill_list(op, &dm, &|| pin_holes_of(ctx, tool))
}

/// `opDrill(op, ctx, P)`: holes along the tool axis, canned cycles; the R plane clears the part and the stock left.
pub fn op_drill(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let p = op["params"].clone();
    let td = pn(&tool, "d");
    let cycle = jv::s(&p, "cycle").to_string();
    let finish: Option<&str> = HOLE_CYCLES.iter().find(|c| **c == cycle).copied();
    if let Some(f) = finish {
        let need = CYCLE_TOOL.iter().find(|c| c.0 == f).map(|c| c.1).unwrap_or("");
        if jv::s(&tool, "kind") != need {
            return Err(t(&format!("mfg.hole.need_{f}"), &[]));
        }
    }
    if finish.is_none() && jv::s(&tool, "kind") != "drill" {
        ctx.warn(t("mfg.drill.not_drill", &[]), None);
    }
    let pitch = if finish == Some("tap") { if jv::truthy(p.get("pitch")) { pn(&p, "pitch") } else { pn(&tool, "pitch") } } else { 0.0 };
    if finish == Some("tap") && (pitch - pn(&tool, "pitch")).abs() > 1e-6 {
        return Err(t("mfg.hole.pitch_tool", &[("op", F::S(fmt(pitch))), ("tool", F::S(fmt(pn(&tool, "pitch"))))]));
    }
    let list = drill_list_of(op, ctx, &tool)?;
    let tip = if finish.is_some() { 0.0 } else { profile(&tool).tip().unwrap_or(0.0) };
    let mut cham = if finish.is_none() && pn(&p, "chamferDia") > 0.0 { pn(&p, "chamferDia") } else { 0.0 };
    if cham != 0.0 && !(tip > 0.0) {
        ctx.warn(t("mfg.drill.chamfer_flat", &[]), None);
        cham = 0.0;
    }
    if cham > td + 1e-9 {
        return Err(t("mfg.drill.chamfer_wide", &[("dia", F::S(fmt(cham))), ("d", F::S(fmt(td)))]));
    }
    let mut sizes: Vec<String> = Vec::new();
    for x in &list {
        let s = fmt(pn(x, "d"));
        if !sizes.contains(&s) {
            sizes.push(s);
        }
    }
    if finish == Some("tap") {
        for s in &sizes {
            if td <= js::str_num(s) + 0.01 {
                ctx.warn(t("mfg.hole.tap_small", &[("hole", F::S(s.clone())), ("d", F::S(fmt(td)))]), None);
            }
        }
    } else if cham == 0.0 {
        for s in &sizes {
            if (js::str_num(s) - td).abs() > 0.01 {
                ctx.warn(t("mfg.drill.size", &[("hole", F::S(s.clone())), ("d", F::S(fmt(td)))]), None);
            }
        }
    }
    let mut how = if jv::truthy(p.get("order")) { jv::s(&p, "order").to_string() } else { "near".to_string() };
    if how == "picked" && (jv::truthy(op.get("pinHoles")) || jv::arr(op["geo"].get("faces")).is_empty()) {
        how = "near".into();
        ctx.info_set("noPickOrder", Value::Bool(true));
    }
    let order = order_holes(&list, &how, [model.stock.min[0], model.stock.min[1]]);
    ctx.info_set("order", Value::String(how));
    ctx.info_set("travel", jv::num(travel_of(&order)));
    let h = heights(ctx, &p, None, None);
    let kind = if cham != 0.0 { "drill".to_string() } else { cycle.clone() };
    let mut holes: Vec<Value> = Vec::new();
    for x in &order {
        let through = jv::truthy(x.get("through"));
        let mut bottom = if cham != 0.0 {
            pn(x, "top") - (tip * cham) / td
        } else if through {
            pn(x, "bottom") - pn(&p, "breakthrough") - if truthy_p(&p, "fullDiameter") { tip } else { 0.0 }
        } else {
            pn(x, "bottom")
        };
        if finish == Some("tap") && pn(&p, "tapDepth") > 0.0 {
            let end = pn(x, "top") - pn(&p, "tapDepth");
            if end > pn(x, "bottom") + 1e-9 {
                bottom = end;
            } else if !through && end < pn(x, "bottom") - 1e-9 {
                ctx.warn(
                    t(
                        "mfg.hole.tap_floor",
                        &[("depth", F::S(fmt(pn(&p, "tapDepth")))), ("hole", F::S(fmt(pn(x, "top") - pn(x, "bottom"))))],
                    ),
                    None,
                );
            }
        } else if finish == Some("tap") && !through {
            ctx.warn(t("mfg.hole.tap_blind", &[]), None);
        }
        let c = pk(x, "c");
        let above = js::max(pn(x, "top"), ctx.stock_at(c[0], c[1], td / 2.0 + 1.0));
        holes.push(jv::obj(vec![
            ("at", jv::pt2(c)),
            ("top", jv::num(pn(x, "top"))),
            ("z", jv::num(bottom)),
            ("r", jv::num(js::min(h.retract, above + pn(&p, "rPlane")))),
            ("q", jv::num(if finish.is_some() || kind == "drill" { 0.0 } else { pn(&p, "peck") })),
            ("ret", Value::String("r".into())),
        ]));
    }
    if cham != 0.0 {
        ctx.info_set("chamferDepth", jv::num((tip * cham) / td));
    }
    for i in 0..holes.len().saturating_sub(1) {
        let (a, b) = (&holes[i], &holes[i + 1]);
        let rz = js::min(pn(a, "r"), pn(b, "r"));
        let st = crate::cam_paths::swept_top(pk(a, "at"), pk(b, "at"), td / 2.0 + 1.0, &|x, y| model.height_at(x, y), &|x, y, r| {
            ctx.stock_at(x, y, r)
        });
        let lowered = ctx.clamp_z.is_some_and(|c| rz < c - 1e-9);
        if st > rz - 0.5 || lowered {
            jv::set(&mut holes[i], "ret", Value::String("init".into()));
        }
    }
    let first = holes.first().cloned().ok_or("Cannot read properties of undefined (reading 'at')")?;
    let f_at = pk(&first, "at");
    pa.rapid(f_at[0], f_at[1], h.clearance);
    pa.rapid_z(h.retract);
    let dwell = if pn(&p, "dwell") > 0.0 && finish != Some("tap") { pn(&p, "dwell") } else { 0.0 };
    let reduce = if finish.is_none() && kind != "drill" && pn(&p, "peckReduce") > 0.0 { pn(&p, "peckReduce") } else { 0.0 };
    let qmin = if reduce != 0.0 { opt_f(p.get("peckMin")).unwrap_or(js::min(PECK_MIN, pn(&p, "peck"))) } else { 0.0 };
    if reduce != 0.0 && qmin > pn(&p, "peck") {
        ctx.warn(t("mfg.drill.peck_min_over", &[("min", F::S(fmt(qmin))), ("peck", F::S(fmt(pn(&p, "peck"))))]), None);
    }
    if finish == Some("tap") {
        let v = pitch * pn(&ctx.sp, "rpm");
        jv::set(&mut ctx.sp, "feed", jv::num(v));
        jv::set(&mut ctx.sp, "plunge", jv::num(v));
        ctx.info_set("pitch", jv::num(pitch));
    }
    if let Some(f) = finish {
        ctx.info_set("cycle", Value::String(f.to_string()));
    }
    let sp = ctx.sp.clone();
    let mut mv = vec![
        ("k", Value::String("cycle".into())),
        ("kind", Value::String(kind.clone())),
        ("init", jv::num(h.retract)),
        ("f", jv::num(pn(&sp, "plunge"))),
        ("holes", Value::Array(holes.clone())),
    ];
    if dwell != 0.0 {
        mv.push(("dwell", jv::num(dwell)));
    }
    if reduce != 0.0 {
        mv.push(("reduce", jv::num(reduce)));
        mv.push(("qmin", jv::num(qmin)));
    }
    if finish == Some("tap") {
        mv.push(("pitch", jv::num(pitch)));
        if truthy_p(&tool, "leftHand") {
            mv.push(("left", Value::Bool(true)));
        }
    }
    if finish == Some("bore") && jv::s(&p, "boreOut") == "stop" {
        mv.push(("out", Value::String("stop".into())));
    }
    pa.moves.push(jv::obj(mv));
    let deep = holes.iter().fold(f64::NEG_INFINITY, |m, x| js::max(m, pn(x, "r") - pn(x, "z")));
    if reduce != 0.0 {
        let steps = peck_steps(pn(&p, "peck"), reduce, qmin, deep, 100000);
        ctx.info_set("pecks", Value::Array(steps.into_iter().map(|v| jv::num(js::fixed_num(v, 3))).collect()));
    }
    let last = holes[holes.len() - 1].clone();
    let l_at = pk(&last, "at");
    pa.pos = Some([l_at[0], l_at[1], if jv::s(&last, "ret") == "r" { pn(&last, "r") } else { h.retract }]);
    pa.rapid_z(h.clearance);
    ctx.info_set("holes", jv::unum(holes.len()));
    if deep > pn(&tool, "fluteLen") {
        ctx.warn(
            t("mfg.drill.deep", &[("depth", F::S(fmt(deep))), ("flute", F::S(fmt(pn(&tool, "fluteLen"))))]),
            flute_fix(Some(&tool), deep),
        );
    }
    Ok(())
}

// ---------------------------------------------------------------- chamfer

/// `opChamfer(op, ctx, P)`: a chamfer mill along an outline, offset so the cone cuts the asked width.
pub fn op_chamfer(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    if jv::s(&tool, "kind") != "chamfer" {
        return Err(t("mfg.chamfer.tool", &[]));
    }
    let pi = std::f64::consts::PI;
    let beta = ((pn(&tool, "angle") / 2.0) * pi) / 180.0;
    let rt = pn(&tool, "tipD") / 2.0;
    let depth = pn(&p, "width") / js::tan(beta);
    let off = rt + pn(&p, "tipOffset") * js::tan(beta);
    if rt + (depth + pn(&p, "tipOffset")) * js::tan(beta) > pn(&tool, "d") / 2.0 + 1e-9 {
        return Err(t(
            "mfg.chamfer.small",
            &[("width", F::S(fmt(pn(&p, "width")))), ("tip", F::S(fmt(pn(&p, "tipOffset")))), ("d", F::S(fmt(pn(&tool, "d"))))],
        ));
    }
    let sets = outline_sets(op, ctx, "outside", truthy_p(&p, "holes"))?;
    if sets.iter().any(|x| x.open) {
        return Err(t("mfg.edges.not_closed", &[]));
    }
    if sets.is_empty() {
        return Err(t("mfg.chamfer.pick", &[]));
    }
    for set in &sets {
        let zt = set.z.unwrap_or(f64::NAN) - depth - pn(&p, "tipOffset");
        let grow = set.side == "outside";
        let mut paths = o::offset_region(&set.loops, if grow { -off } else { off }, o::TOL);
        if grow {
            paths = paths.iter().map(|l| o::reverse_loop(l)).collect();
        }
        let h = heights(ctx, &p, None, Some(zt));
        for path0 in &paths {
            let from = match pa.pos {
                Some(q) => [q[0], q[1]],
                None => pk(&path0[0], "s"),
            };
            let (lp, _) = o::start_nearest(path0, from).ok_or("Cannot read properties of null (reading 'loop')")?;
            let s = pk(&lp[0], "s");
            if pa.pos.is_none() {
                pa.rapid(s[0], s[1], h.clearance);
            }
            pa.rapid_z(h.retract);
            pa.rapid(s[0], s[1], h.retract);
            pa.rapid_z(js::max(set.z.unwrap_or(f64::NAN), zt) + pn(&p, "feedHeight"));
            pa.feed_z(zt, pn(&sp, "plunge"))?;
            pa.loop_(&lp, zt, pn(&sp, "feed"));
            pa.rapid_z(h.retract);
        }
    }
    if pa.pos.is_some() {
        let z = ctx.end_z(&p);
        pa.rapid_z(z);
    }
    ctx.info_set("depth", jv::num(depth));
    Ok(())
}

// ---------------------------------------------------------------- adaptive

/// `drilledHoles(op, ctx)`: the holes the Drill operations before this one have drilled.
pub fn drilled_holes_of(op: &Value, ctx: &Ctx) -> Vec<Value> {
    crate::cam_ops::drilled_holes(op, &ctx.study, pn(&ctx.tool, "d"), &|d, tool| drill_list_of(d, ctx, tool))
}

/// `opAdaptive(op, ctx, P)`: constant-engagement clearing of the same regions as a pocket.
pub fn op_adaptive(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let td = pn(&tool, "d");
    let rr = td / 2.0;
    let w = pn(&p, "engagement") * td;
    if !is_mill(&tool) || jv::s(&tool, "kind") == "chamfer" {
        return Err(t("cam.adaptive.err.tool", &[]));
    }
    let regs = pocket_regions(op, ctx, &tool)?;
    if regs.is_empty() {
        return Err(t("cam.adaptive.err.pick", &[]));
    }
    let drilled = jv::s(&p, "entry") == "drilled";
    if drilled && ((ctx.two_sided && jv::s(op, "side") == "b") || is_tilted(op.get("orient"))) {
        return Err(t("cam.adaptive.err.drilled_frame", &[]));
    }
    let holes = if drilled { drilled_holes_of(op, ctx) } else { Vec::new() };
    let mut started = false;
    let leave = pn(&p, "leave");
    for reg in &regs {
        let bottom0 = reg.bottom - if reg.through { pn(&p, "breakthrough") } else { 0.0 };
        let h = heights(ctx, &p, None, Some(bottom0));
        let zs = levels(h.top, h.bottom + pn(&p, "leaveAxial"), pn(&p, "stepdown"))?;
        if zs.is_empty() {
            ctx.warn(t("cam.adaptive.warn.nothing", &[("what", F::S(reg.what.clone()))]), None);
            continue;
        }
        let wall_gap = |x: &Value| o::dist_to_loops(pk(x, "c"), &reg.loops, f64::NEG_INFINITY);
        let mut here: Vec<&Value> =
            holes.iter().filter(|x| o::inside(&reg.loops, pk(x, "c")) && wall_gap(x) >= rr + leave - 1e-6).collect();
        here.sort_by(|a, b| {
            let d = wall_gap(b) - wall_gap(a);
            if d < 0.0 {
                std::cmp::Ordering::Less
            } else if d > 0.0 {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        let mut made: Vec<(Option<usize>, crate::cam_adaptive::Adaptive)> = Vec::new();
        let hole_at = |z: f64| -> Option<usize> { here.iter().position(|x| pn(x, "full") <= z + 1e-6) };
        let passes_for = |made: &mut Vec<(Option<usize>, crate::cam_adaptive::Adaptive)>, hi: Option<usize>| -> Result<usize, String> {
            if let Some(i) = made.iter().position(|m| m.0 == hi) {
                return Ok(i);
            }
            let mut ao = AdaptiveOpts::new(rr, w);
            ao.leave = leave;
            ao.helix_r = Some(pn(&p, "helixR") * td);
            ao.entry = hi.map(|i| (pk(here[i], "c"), pn(here[i], "r")));
            let a = adaptive_passes(&reg.loops, &ao)?;
            made.push((hi, a));
            Ok(made.len() - 1)
        };
        let a0 = match passes_for(&mut made, hole_at(zs[0])) {
            Ok(i) => i,
            Err(_) => {
                ctx.warn(t("cam.adaptive.warn.fit", &[("d", F::S(fmt(td))), ("what", F::S(reg.what.clone()))]), None);
                continue;
            }
        };
        ctx.info_add("passes", made[a0].1.passes.len() as f64);
        let eng = jv::obj(vec![
            ("w", jv::num(w)),
            ("angle", jv::num(js::acos(1.0 - js::min(1.0, w / rr)) * 180.0 / std::f64::consts::PI)),
            ("cell", jv::num(made[a0].1.cell)),
        ]);
        ctx.info_set("engagement", eng);
        if drilled && zs.iter().any(|&z| hole_at(z).is_none()) {
            ctx.warn(t("cam.adaptive.warn.no_hole", &[("what", F::S(reg.what.clone())), ("d", F::S(fmt(td)))]), None);
        }
        let walls = o::offset_region(&reg.loops, rr + leave, o::TOL);
        let mut z_from = h.top;
        for &z in &zs {
            let hi = hole_at(z);
            let ai = passes_for(&mut made, hi)?;
            let a = made[ai].1.clone();
            let (c, er) = (a.entry_c, a.entry_r);
            let start = [c[0] + er, c[1]];
            if !started {
                pa.rapid(start[0], start[1], h.clearance);
                started = true;
            } else {
                pa.rapid_z(h.retract);
                pa.rapid(start[0], start[1], h.retract);
            }
            pa.rapid_z((if hi.is_some() { z } else { z_from }) + pn(&p, "feedHeight"));
            if hi.is_some() {
                pa.feed_z(z, pn(&sp, "plunge"))?;
                ctx.info_add("drilled", 1.0);
            } else if er > 0.05 {
                let pitch = 2.0 * std::f64::consts::PI * er * js::tan((pn(&p, "rampAngle") * std::f64::consts::PI) / 180.0);
                let dz = z_from + pn(&p, "feedHeight") - z;
                let turns = js::max(1.0, (dz / pitch).ceil());
                let circ = o::circle(c, er, true, 0.0);
                let run: Vec<Value> = (0..js::count(turns, 1_000_000)).map(|_| circ.clone()).collect();
                pa.ramp(&run, z_from + pn(&p, "feedHeight"), z, pn(&sp, "plunge"));
                pa.loop_(&[circ], z, pn(&sp, "feed"));
            } else {
                pa.feed_z(z, pn(&sp, "plunge"))?;
            }
            for (i, lp) in a.passes.iter().enumerate() {
                if i == 0 || a.links.get(i - 1).copied() == Some("down") {
                    pa.feed(lp[0][0], lp[0][1], z, pn(&sp, "feed"));
                } else {
                    pa.rapid_z(h.retract);
                    pa.rapid(lp[0][0], lp[0][1], h.retract);
                    pa.rapid_z(z_from + pn(&p, "feedHeight"));
                    pa.feed_z(z, pn(&sp, "plunge"))?;
                }
                let closed = a.closed.get(i).copied().unwrap_or(false);
                let mut seq: Vec<P2> = lp.iter().skip(1).copied().collect();
                if closed {
                    seq.push(lp[0]);
                }
                for q in seq {
                    pa.feed(q[0], q[1], z, pn(&sp, "feed"));
                }
            }
            for wl in &walls {
                let here_p = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
                let (lp, _) = o::start_nearest(wl, here_p).ok_or("Cannot read properties of null (reading 'loop')")?;
                let s0 = pk(&lp[0], "s");
                let cur = pa.pos.map(|q| [q[0], q[1]]).ok_or("Cannot read properties of null (reading '0')")?;
                if safe_link(cur, s0, &reg.loops, rr + leave, false) {
                    pa.feed(s0[0], s0[1], z, pn(&sp, "feed"));
                } else {
                    pa.rapid_z(h.retract);
                    pa.rapid(s0[0], s0[1], h.retract);
                    pa.rapid_z(z_from + pn(&p, "feedHeight"));
                    pa.feed_z(z, pn(&sp, "plunge"))?;
                }
                pa.loop_(&lp, z, pn(&sp, "feed"));
            }
            z_from = z;
        }
        pa.rapid_z(h.retract);
    }
    if pa.pos.is_some() {
        let z = ctx.end_z(&p);
        pa.rapid_z(z);
    }
    Ok(())
}

/// The operations of cam-paths.js itself (`OPS` minus the ones other modules own).
pub fn paths_ops() -> Vec<(&'static str, crate::cam_ctx::OpFn)> {
    vec![
        ("face", op_face),
        ("pocket", op_pocket),
        ("adaptive", op_adaptive),
        ("contour", op_contour),
        ("drill", op_drill),
        ("chamfer", op_chamfer),
    ]
}
