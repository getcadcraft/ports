//! cam-paths.js — the helpers the operations stand on, as far as they need no operation context beyond what is passed in
//! (0.17.0): [`safe_link`], [`inside_along`], [`lifted`], [`end_z`], [`offset_tree`], [`raster_passes`], [`has_detail`],
//! [`detail_of`], [`clamp_floor`], [`pin_hole_list`], [`drill_list`] and [`drilled_holes`]. The model's face queries
//! (`faceIndex`, `cylinderInfo`, `holes`, `heightAt`) are closures. The operations themselves (`opContour`, `opPocket`, ...)
//! write moves through the whole context graph and are not here.

use crate::cam::{pin_dia_of, pin_problem};
use crate::cam_2d::{Piece, scan_rows, zigzag};
use crate::cam_fixcheck::fixture_refusal;
use crate::cam_fixtures::obstacles;
use crate::cam_holes::in_diameter_range;
use crate::cam_kin::is_tilted;
use crate::cam_offset as o;
use crate::cam_tools::profile;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

type P2 = [f64; 2];
/// `CLAMP_MARGIN` (cam.js): mm above the tallest fixture top.
pub const CLAMP_MARGIN: f64 = 5.0;
/// `HOLE_ROOM`: the room a cutter needs beside a drilled hole's wall.
pub const HOLE_ROOM: f64 = 0.2;

fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn dist(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}

/// `safeLink(a, b, region, dmin, grow)`: is the straight move a -> b (2D) at least dmin from every wall of the region and
/// inside it (outside it with `grow`)?
pub fn safe_link(a: P2, b: P2, region: &[Vec<Value>], dmin: f64, grow: bool) -> bool {
    let l = dist(a, b);
    let n = js::max(1.0, (l / 0.25).ceil()) as i64;
    for i in 0..=n {
        let q = [a[0] + ((b[0] - a[0]) * i as f64) / n as f64, a[1] + ((b[1] - a[1]) * i as f64) / n as f64];
        if o::inside(region, q) == grow {
            return false;
        }
        if o::dist_to_loops(q, region, dmin - 1e-6) < dmin - 1e-6 {
            return false;
        }
    }
    true
}

/// `insideAlong(a, b, loops)`: is every sample of the straight move a -> b (the end points apart) inside the loops?
pub fn inside_along(a: P2, b: P2, loops: &[Vec<Value>]) -> bool {
    let n = js::max(1.0, (dist(a, b) / 0.25).ceil()) as i64;
    for i in 1..n {
        if !o::inside(loops, [a[0] + ((b[0] - a[0]) * i as f64) / n as f64, a[1] + ((b[1] - a[1]) * i as f64) / n as f64]) {
            return false;
        }
    }
    true
}

/// `lifted(ctx, z)`: a height lifted to clear the fixtures when the setup asks for it (`clamp_z`, work frame).
pub fn lifted(clamp_z: Option<f64>, z: f64) -> f64 {
    match clamp_z {
        None => z,
        Some(c) => js::max(z, c),
    }
}

/// `endZ(ctx, p)`: the height the tool returns to when an operation ends.
pub fn end_z(clamp_z: Option<f64>, stock_top: f64, params: &Value) -> f64 {
    lifted(clamp_z, stock_top + jv::n(params, "clearance"))
}

fn loops_of_value(v: Option<&Value>) -> Vec<Vec<Value>> {
    jv::arr(v).iter().map(|l| jv::arr(Some(l)).to_vec()).collect()
}
fn loops_json(l: &[Vec<Value>]) -> Value {
    Value::Array(l.iter().map(|x| Value::Array(x.clone())).collect())
}

fn components(loops: &[Vec<Value>], d: f64) -> Vec<Value> {
    let outers: Vec<&Vec<Value>> = loops.iter().filter(|l| o::loop_area(l) > 0.0).collect();
    let holes: Vec<&Vec<Value>> = loops.iter().filter(|l| o::loop_area(l) < 0.0).collect();
    let mut comps: Vec<(Vec<Vec<Value>>, f64)> = outers.iter().map(|l| (vec![(*l).clone()], o::loop_area(l))).collect();
    for h in holes {
        let q = o::point_at(&h[0], 0.0);
        let mut owners: Vec<usize> = (0..comps.len()).filter(|&k| o::inside(&[comps[k].0[0].clone()], q)).collect();
        owners.sort_by(|&a, &b| {
            let (x, y) = (comps[a].1, comps[b].1);
            if x < y {
                std::cmp::Ordering::Less
            } else if x > y {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        if let Some(&k) = owners.first() {
            comps[k].0.push(h.clone());
        }
    }
    comps
        .into_iter()
        .map(|(ls, area)| {
            jv::obj(vec![("d", jv::num(d)), ("loops", loops_json(&ls)), ("children", Value::Array(vec![])), ("area", jv::num(area))])
        })
        .collect()
}

/// `offsetTree(region, d0, s)`: offset levels d0, d0 + s, ... as a tree of components: node `{d, loops (outer first, then
/// its holes), children, area}`.
pub fn offset_tree(region: &[Vec<Value>], d0: f64, s: f64) -> Vec<Value> {
    let mut lv: Vec<Vec<Value>> = Vec::new();
    for k in 0..10000 {
        let d = d0 + f64::from(k) * s;
        let ls = o::offset_region(region, d, o::TOL);
        if ls.is_empty() {
            break;
        }
        lv.push(components(&ls, d));
    }
    for k in (1..lv.len()).rev() {
        let level = lv[k].clone();
        for c in level {
            let q = o::point_at(&c["loops"][0][0], 0.0);
            let parent = lv[k - 1].iter().position(|pc| o::inside(&loops_of_value(pc.get("loops")), q)).or(if lv[k - 1].is_empty() {
                None
            } else {
                Some(0)
            });
            if let Some(pi) = parent {
                let mut kids: Vec<Value> = jv::arr(lv[k - 1][pi].get("children")).to_vec();
                kids.push(c);
                jv::set(&mut lv[k - 1][pi], "children", Value::Array(kids));
            }
        }
    }
    lv.into_iter().next().unwrap_or_default()
}

/// What `rasterPasses` answers: the offset core, the runs of back-and-forth passes and the number of passes (`ctx.info.passes`).
pub struct Raster {
    pub core: Vec<Vec<Value>>,
    pub runs: Vec<Vec<Piece>>,
    pub passes: f64,
}

/// `rasterPasses(region, d0, step, ctx)`: the region's core and the zig-zag passes across it at the op's `angle`.
pub fn raster_passes(region: &[Vec<Value>], d0: f64, step: f64, angle: f64) -> Raster {
    let core = o::offset_region(region, d0, o::TOL);
    let rows = scan_rows(&core, step, angle);
    let passes = rows.iter().fold(0.0, |n, r| n + r.len() as f64);
    let runs = zigzag(&rows, &|a, b| safe_link(a, b, region, d0, false));
    Raster { core, runs, passes }
}

/// `hasDetail(op, ctx)`: is a detail operation following this one?
pub fn has_detail(study: &Value, op: &Value) -> bool {
    jv::arr(study.get("ops"))
        .iter()
        .any(|x| jv::strict_eq(x.get("restOf"), op.get("id")) && jv::s(x, "type") == jv::s(op, "type") && !jv::truthy(x.get("suppressed")))
}

/// What `detailOf` answers: the main operation, its tool and the detail operation with the main one's geometry and numbers.
pub struct Detail {
    pub main: Value,
    pub tool: Value,
    pub op: Value,
}

/// `detailOf(op, ctx)`: the main operation a detail operation follows, with its tool; the detail operation's own cutting
/// numbers laid over it. `tool_d` is the detail tool's diameter (`ctx.tool.d`). A cutting number the detail operation
/// lacks is left as the main operation has it.
pub fn detail_of(study: &Value, op: &Value, tool_d: f64) -> Result<Detail, String> {
    let main = jv::arr(study.get("ops"))
        .iter()
        .find(|x| jv::strict_eq(x.get("id"), op.get("restOf")) && jv::s(x, "type") == jv::s(op, "type") && !jv::truthy(x.get("restOf")))
        .cloned();
    let Some(main) = main else { return Err(t("mfg.detail.no_main", &[])) };
    let tool = jv::arr(study.get("tools")).iter().find(|x| jv::strict_eq(x.get("id"), main.get("tool"))).cloned();
    let Some(tool) = tool else { return Err(t("mfg.detail.no_main_tool", &[("name", F::S(jv::s(&main, "name").to_string()))])) };
    if !(tool_d < jv::n(&tool, "d") - 1e-9) {
        return Err(t("mfg.detail.not_smaller", &[("d", F::S(fmt(tool_d))), ("main", F::S(fmt(jv::n(&tool, "d"))))]));
    }
    let own = &op["params"];
    let mut params = main["params"].clone();
    for k in ["clearance", "retract", "feedHeight", "stepdown", "rampAngle"] {
        if let Some(v) = own.get(k) {
            jv::set(&mut params, k, v.clone());
        }
    }
    jv::set(&mut params, "reliefs", "none".into());
    if jv::s(op, "type") == "pocket" {
        for k in ["stepover", "entry", "helixR"] {
            if let Some(v) = own.get(k) {
                jv::set(&mut params, k, v.clone());
            }
        }
    }
    if jv::truthy(main["params"].get("finish")) {
        jv::set(&mut params, "leave", jv::num(0.0));
        jv::set(&mut params, "leaveAxial", jv::num(0.0));
        jv::set(&mut params, "finish", Value::Bool(false));
    }
    let mut dop = op.clone();
    jv::set(&mut dop, "geo", main.get("geo").cloned().unwrap_or(Value::Null));
    jv::set(&mut dop, "params", params);
    Ok(Detail { main, tool, op: dop })
}

/// `clampFloor(study, model)`: the lowest height (work frame) a setup that keeps its moves above the clamps allows, or None.
/// `sheet` = `model.sheet`, `origin` = `model.origin`.
pub fn clamp_floor(study: &Value, sheet: bool, origin: [f64; 3]) -> Option<f64> {
    let s = &study["setup"];
    let fixtures = jv::arr(s.get("fixtures"));
    if !jv::truthy(s.get("clampClear")) || fixtures.is_empty() || sheet || fixture_refusal(study).is_some() {
        return None;
    }
    let top = obstacles(fixtures, origin)
        .iter()
        .fold(f64::NEG_INFINITY, |m, ob| js::max(m, jv::as_num(jv::arr(ob.get("max")).get(2)).unwrap_or(f64::NAN)));
    let margin = match s.get("clampMargin") {
        Some(v) if !v.is_null() => jv::as_num(Some(v)).unwrap_or(f64::NAN),
        _ => CLAMP_MARGIN,
    };
    Some(top + margin)
}

/// `pinHoleList(ctx)`: the dowel holes of a two-sided job: `[{c, r, d, top, bottom, through}]`. `sides` = `ctx.setup.sides`,
/// `main_model` = `ctx.mainModel` (its `stock0`), `tool` = `ctx.tool`, `study` for its operations and tools, `height_at` the
/// main model's `heightAt`.
pub fn pin_hole_list(
    study: &Value,
    sides: &Value,
    main_model: &Value,
    tool: &Value,
    height_at: &dyn Fn(f64, f64) -> f64,
) -> Result<Vec<Value>, String> {
    let d = pin_dia_of(sides, Some(tool));
    let used: Vec<&Value> = jv::arr(study.get("ops"))
        .iter()
        .filter(|x| !jv::truthy(x.get("suppressed")) && jv::s(x, "type") != "drill")
        .filter_map(|x| x.get("tool"))
        .collect();
    let tr = jv::arr(study.get("tools"))
        .iter()
        .filter(|x| used.iter().any(|u| jv::strict_eq(Some(*u), x.get("id"))))
        .fold(0.0, |m, x| js::max(m, jv::n(x, "d") / 2.0));
    let mut out = Vec::new();
    for q in jv::arr(sides.get("pins")) {
        let a = jv::arr(Some(q));
        let p = [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)];
        if let Some(why) = pin_problem(main_model, sides, &p, tr, d, height_at) {
            return Err(why);
        }
        let s0 = &main_model["stock0"];
        let depth = match sides.get("pinDepth") {
            Some(v) if !v.is_null() => jv::as_num(Some(v)).unwrap_or(f64::NAN),
            _ => 6.0,
        };
        let top = jv::as_num(jv::arr(s0.get("max")).get(2)).unwrap_or(f64::NAN);
        let bottom = jv::as_num(jv::arr(s0.get("min")).get(2)).unwrap_or(f64::NAN) - depth;
        out.push(jv::obj(vec![
            ("c", jv::pt2(p)),
            ("r", jv::num(d / 2.0)),
            ("d", jv::num(d)),
            ("top", jv::num(top)),
            ("bottom", jv::num(bottom)),
            ("through", Value::Bool(false)),
        ]));
    }
    Ok(out)
}

/// The model queries `drillList` makes.
pub struct DrillModel<'a> {
    pub face_index: &'a dyn Fn(&Value) -> i64,
    pub cylinder_info: &'a dyn Fn(i64) -> Option<Value>,
    pub holes: &'a dyn Fn() -> Vec<Value>,
}

/// `drillList(op, ctx)`: the holes a Drill operation works: `[{c, r, d, top, bottom, through, ...}]`. `pin_holes` is the
/// `pinHoleList(ctx)` of an operation that drills the pin holes.
pub fn drill_list(op: &Value, m: &DrillModel, pin_holes: &dyn Fn() -> Result<Vec<Value>, String>) -> Result<Vec<Value>, String> {
    let p = &op["params"];
    let mut list: Vec<Value> = Vec::new();
    for r in jv::arr(op["geo"].get("faces")) {
        let i = (m.face_index)(r);
        if i < 0 {
            return Err(t("mfg.drill.gone", &[("name", F::S(jv::s(r, "name").to_string()))]));
        }
        let h = (m.cylinder_info)(i);
        let Some(h) = h.filter(|h| jv::truthy(h.get("hole")) && jv::truthy(h.get("full"))) else {
            return Err(t("mfg.drill.pick_holes", &[]));
        };
        let mut v = h.clone();
        jv::set(&mut v, "d", jv::num(2.0 * jv::n(&h, "r")));
        list.push(v);
    }
    if jv::truthy(op.get("pinHoles")) {
        list = pin_holes()?;
    }
    let num_or0 = |k: &str| if jv::truthy(p.get(k)) { jv::n(p, k) } else { 0.0 };
    let (lo, hi) = (num_or0("diaMin"), num_or0("diaMax"));
    let ranged = lo > 0.0 || hi > 0.0;
    if list.is_empty() && ranged {
        if hi > 0.0 && lo > hi {
            return Err(t("mfg.drill.range_order", &[]));
        }
        list = (m.holes)().into_iter().filter(|x| in_diameter_range(jv::n(x, "d"), lo, hi)).collect();
        if list.is_empty() {
            return Err(t("mfg.drill.range_none", &[]));
        }
    }
    if list.is_empty() && jv::n(p, "diameter") > 0.0 {
        list = (m.holes)().into_iter().filter(|x| (jv::n(x, "d") - jv::n(p, "diameter")).abs() < 1e-3).collect();
    }
    if list.is_empty() {
        return Err(t("mfg.drill.pick", &[]));
    }
    Ok(list)
}

/// `drilledHoles(op, ctx)`: the holes drilled by earlier Drill operations that a cutter of diameter `tool_d` can still work
/// round: `[{c, r, full}]`. `list_of(d, tool)` is `drillList(d, {...ctx, tool, op: d})`; an operation it refuses is skipped.
pub fn drilled_holes(op: &Value, study: &Value, tool_d: f64, list_of: &dyn Fn(&Value, &Value) -> Result<Vec<Value>, String>) -> Vec<Value> {
    let mut out = Vec::new();
    let ops = jv::arr(study.get("ops"));
    let upto = ops.iter().position(|x| jv::strict_eq(x.get("id"), op.get("id"))).unwrap_or(0);
    let is_b = |x: &Value| jv::s(x, "side") == "b";
    for d in &ops[..upto] {
        if jv::s(d, "type") != "drill" || jv::truthy(d.get("suppressed")) || is_b(d) != is_b(op) || is_tilted(d.get("orient")) {
            continue;
        }
        let Some(tool) = jv::arr(study.get("tools")).iter().find(|x| jv::strict_eq(x.get("id"), d.get("tool"))) else { continue };
        if jv::s(tool, "kind") == "chamfer" || jv::n(tool, "d") < tool_d + HOLE_ROOM - 1e-9 {
            continue;
        }
        let tip = profile(tool).tip().unwrap_or(0.0);
        let p = &d["params"];
        if jv::n(p, "chamferDia") > 0.0 && tip > 0.0 {
            continue;
        }
        let Ok(list) = list_of(d, tool) else { continue };
        for x in list {
            let z = if jv::truthy(x.get("through")) {
                jv::n(&x, "bottom") - jv::n(p, "breakthrough") - if jv::truthy(p.get("fullDiameter")) { tip } else { 0.0 }
            } else {
                jv::n(&x, "bottom")
            };
            out.push(jv::obj(vec![
                ("c", x.get("c").cloned().unwrap_or(Value::Null)),
                ("r", jv::num(jv::n(tool, "d") / 2.0)),
                ("full", jv::num(z + tip)),
            ]));
        }
    }
    out
}
