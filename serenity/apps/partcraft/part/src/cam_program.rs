//! cam-paths.js `generateProgram` and `clampFloor` (0.17.0): every operation's toolpath, in order, with the stock simulated
//! after each one so later operations see the stock that is left, the shank and holder checked against the part, the
//! part at more places, and the fixtures checked at the end.
//!
//! The operation functions come from [`op_table`]. An operation type whose function is not ported yet answers its path with the
//! error `mfg.op.not_built`, as the JS does for a type it does not know.
//!
//! Known difference: the holder check reads the stock as the simulation left it BEFORE the operation (a snapshot), where the
//! JS reads the live stock after each segment; the part and fixture checks are exact.

use crate::cam::{can_tilt, default_params, effective_setup, op_group, side_limits};
use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_fixcheck::{check_program_fixtures, fixture_refusal};
use crate::cam_fixes::overlap_fix;
use crate::cam_holder::{Model as HModel, Part, StockSim, create_check, holder_warnings};
use crate::cam_kin::{is_tilted, orient_key};
use crate::cam_materials::material_of;
use crate::cam_model::{Model, machine_model};
use crate::cam_ops::clamp_floor;
use crate::cam_paths::{Path, kin_problem, segments};
use crate::cam_pattern::place_sections;
use crate::cam_tools::speeds;
use crate::cam_zmap::{RunResult, Sim, SimOpts, Watch};
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;

/// A simulation shared between the context (`stockAt`) and the program (`run`).
pub type SharedSim = Rc<RefCell<Sim>>;

/// `OPS`: the operation function of a type (None = not built here).
pub fn op_table(ty: &str) -> Option<OpFn> {
    crate::cam_paths_ops::paths_ops()
        .into_iter()
        .chain(crate::cam_finish_ops::finish_ops())
        .chain(crate::cam_rough_ops::rough_ops())
        .chain(crate::cam_waterline_ops::waterline_ops())
        .chain(crate::cam_probe_ops::probe_ops())
        .chain(crate::cam_bore_ops::bore_ops())
        .chain(crate::cam_radial_ops::radial_ops())
        .chain(crate::cam_flats_ops::flats_ops())
        .chain(crate::cam_multi_ops::multi_ops())
        .chain(crate::cam_turn_ops::turn_ops())
        .chain(crate::cam_deburr_ops::deburr_ops())
        .find(|(k, _)| *k == ty)
        .map(|(_, f)| f)
}

/// The options of `generateProgram(study, regen, {sim, model, only, extraOps, simFor, cell3d, progress})`.
#[derive(Default)]
pub struct GenOpts<'a> {
    pub sim: Option<SharedSim>,
    pub model: Option<Rc<Model>>,
    pub only: Option<Vec<String>>,
    pub extra_ops: Vec<(String, OpFn)>,
    /// `simFor(model)`: a simulation of its own for a tilted direction or side B
    pub sim_for: Option<&'a dyn Fn(Rc<Model>) -> Option<SharedSim>>,
    pub cell3d: f64,
    pub progress: Option<Rc<dyn Fn(f64)>>,
}

/// What `generateProgram` answers.
pub struct Program {
    /// the model of side A / the setup's frame
    pub model: Rc<Model>,
    /// every operation's path (JSON: `{op, tool, speeds, moves, warnings, info, ...}` or `{op, error, ...}`)
    pub paths: Vec<Value>,
    pub setup: Value,
    pub tools: Vec<Value>,
    /// orient key -> (model, simulation)
    pub tilted: Vec<(String, Rc<Model>, Option<SharedSim>)>,
    pub lathe: Option<Value>,
    pub side_b: Option<(Rc<Model>, Option<SharedSim>)>,
    /// with a pattern: the plate replaces the stock (`model.stock`), and the one place's stock is `one`
    pub stock: crate::cam_model::StockBox,
    pub one: Option<crate::cam_model::StockBox>,
}

/// `RunResult` as the JS object.
pub fn run_value(r: &RunResult) -> Value {
    let mut v = jv::obj(vec![("removed", jv::num(r.removed)), ("gouges", jv::unum(r.gouges))]);
    jv::set(&mut v, "at", Value::Array(r.at.iter().map(|a| jv::pt3(*a)).collect()));
    jv::set(&mut v, "rapidCuts", jv::unum(r.rapid_cuts));
    if let Some(ra) = &r.rapid_at {
        jv::set(&mut v, "rapidAt", Value::Array(ra.iter().map(|a| jv::pt3(*a)).collect()));
    }
    if let Some(d) = r.deepest {
        jv::set(&mut v, "deepest", jv::num(d));
    }
    v
}

fn holder_model(m: &Model) -> HModel {
    let mut h = HModel::new(Part::new(m.mesh.positions.clone(), m.mesh.indices.clone()));
    h.box_min = Some(m.box_min);
    h.box_max = Some(m.box_max);
    h.places = m.places.clone().map(Value::Array);
    h
}

/// `clampFloor(study, model)`.
pub fn clamp_floor_of(study: &Value, model: &Model) -> Option<f64> {
    clamp_floor(study, model.sheet, model.origin)
}

/// `generateProgram(study, regen, opts)`: every operation's toolpath, in order.
pub fn generate_program(study: &Value, regen: &Value, opts: &GenOpts) -> Result<Program, String> {
    let setup_eff = effective_setup(study);
    let model: Rc<Model> = match &opts.model {
        Some(m) => Rc::clone(m),
        None => Rc::new(machine_model(regen, &setup_eff, None, "a")?),
    };
    let setup = study.get("setup").cloned().unwrap_or(Value::Null);
    let tools: Vec<Value> = jv::arr(study.get("tools")).to_vec();
    let mut paths: Vec<Value> = Vec::new();
    let mut shared = crate::cam_ctx::Shared::default();
    let mut tilted: Vec<(String, Rc<Model>, Option<SharedSim>)> = Vec::new();
    let mut side_b: Option<(Rc<Model>, Option<SharedSim>)> = None;
    let sides = setup.get("sides").filter(|s| jv::truthy(Some(s)));
    let lim = if sides.is_some() && !model.sheet { sides.map(|s| side_limits(&model.as_value(), s)) } else { None };
    let mut pin_op: Option<Value> = None;
    if let (Some(_), Some(sd)) = (&lim, sides) {
        if !jv::arr(sd.get("pins")).is_empty() && opts.only.as_ref().is_none_or(|o| o.iter().any(|x| x == "pin-holes")) {
            let tl = tools
                .iter()
                .find(|x| jv::strict_eq(x.get("id"), sd.get("pinTool")))
                .or_else(|| tools.iter().find(|x| jv::s(x, "kind") == "drill"));
            let mut params = default_params("drill");
            jv::set(&mut params, "cycle", "drill".into());
            jv::set(&mut params, "breakthrough", jv::num(0.0));
            jv::set(&mut params, "fullDiameter", Value::Bool(false));
            pin_op = Some(jv::obj(vec![
                ("id", "pin-holes".into()),
                ("type", "drill".into()),
                ("name", t("mfg.sides.pin_op", &[]).into()),
                ("tool", tl.and_then(|x| x.get("id").cloned()).unwrap_or(Value::Null)),
                ("side", "a".into()),
                ("pinHoles", Value::Bool(true)),
                ("params", params),
                ("geo", jv::obj(vec![("faces", Value::Array(vec![])), ("edges", Value::Array(vec![]))])),
            ]));
        }
    }
    let mut before: Option<(Value, Rc<Model>, Value)> = None; // (tool id, model, where the last move ended)
    let clamp_z = if model.sheet { None } else { clamp_floor_of(study, &model) };
    let mut list: Vec<Value> = Vec::new();
    if let Some(p) = &pin_op {
        list.push(p.clone());
    }
    list.extend(jv::arr(study.get("ops")).iter().cloned());
    if lim.is_some() {
        // a stable sort: side A first
        list.sort_by_key(|o| jv::s(o, "side") == "b");
    }
    let n_ops = jv::arr(study.get("ops")).len();
    for op in &list {
        if jv::truthy(op.get("suppressed")) {
            paths.push(jv::obj(vec![
                ("op", op.clone()),
                ("suppressed", Value::Bool(true)),
                ("moves", Value::Array(vec![])),
                ("warnings", Value::Array(vec![])),
            ]));
            continue;
        }
        let op_id = js::str_of(op.get("id"));
        if let Some(only) = &opts.only {
            if !only.contains(&op_id) {
                continue;
            }
        }
        let ty = jv::s(op, "type").to_string();
        if ty == "manual" {
            paths.push(jv::obj(vec![
                ("op", op.clone()),
                ("kind", "manual".into()),
                ("name", op.get("name").cloned().unwrap_or(Value::Null)),
                ("lines", if jv::truthy(op.get("lines")) { op["lines"].clone() } else { Value::Array(vec![]) }),
                ("moves", Value::Array(vec![])),
                ("warnings", Value::Array(vec![])),
            ]));
            continue;
        }
        let Some(tool) = tools.iter().find(|x| jv::strict_eq(x.get("id"), op.get("tool"))).cloned() else {
            paths.push(jv::obj(vec![
                ("op", op.clone()),
                ("error", t("mfg.op.choose_tool", &[]).into()),
                ("moves", Value::Array(vec![])),
                ("warnings", Value::Array(vec![])),
            ]));
            continue;
        };
        let mut warnings: Vec<String> = Vec::new();
        let mut fixes: Vec<Value> = Vec::new();
        let mat = material_of(Some(&setup));
        let sp = speeds(&tool, Some(&mat), setup.get("machine"));
        if jv::s(&sp, "clamped") == "max" && !jv::truthy(sp.get("lathe")) {
            warnings.push(t("mfg.speed.clamped", &[("rpm", crate::i18n::F::S(js::str_of(setup["machine"].get("maxRpm"))))]));
        }
        let mut m = Rc::clone(&model);
        let mut sm = opts.sim.clone();
        let mut frame: Option<Value> = None;
        let mut opx = op.clone();
        let setup_res: Result<(), String> = (|| {
            if let Some(lim) = &lim {
                let b = jv::s(op, "side") == "b";
                if b && (op_group(&ty) != Some("mill") || is_tilted(op.get("orient"))) {
                    return Err(t("mfg.sides.refused", &[]));
                }
                let sd = sides.ok_or("sides")?;
                if b {
                    if side_b.is_none() {
                        let mb = Rc::new(machine_model(regen, &setup, None, "b")?);
                        side_b = Some((mb, None));
                    }
                    let needs_sim = side_b.as_ref().is_some_and(|s| s.1.is_none());
                    if needs_sim {
                        let mb = Rc::clone(&side_b.as_ref().ok_or("side b")?.0);
                        let s2: Option<SharedSim> = match &opts.sim {
                            Some(s) => Some(Rc::new(RefCell::new(s.borrow().turned_sim(mb.sim_model(), jv::s(sd, "about"))?))),
                            None => opts.sim_for.and_then(|f| f(Rc::clone(&mb))),
                        };
                        side_b = Some((mb, s2));
                    }
                    let sb = side_b.as_ref().ok_or("side b")?;
                    m = Rc::clone(&sb.0);
                    sm = sb.1.clone();
                }
                let floor = if b { jv::n(lim, "floorB") } else { jv::n(lim, "floorA") };
                if jv::s(&tool, "kind") == "ball"
                    && ["parallel", "scallop", "blend", "radial", "spiral", "waterline"].contains(&ty.as_str())
                    && jv::n(sd, "overlap") < jv::n(&tool, "d") / 2.0 - 1e-9
                {
                    warnings.push(t(
                        "mfg.sides.overlap_ball",
                        &[("r", crate::i18n::F::N(jv::n(&tool, "d") / 2.0)), ("overlap", crate::i18n::F::N(jv::n(sd, "overlap")))],
                    ));
                    if let Some(f) = overlap_fix(&tool, jv::n(sd, "overlap")) {
                        fixes.push(jv::obj(vec![("at", jv::unum(warnings.len() - 1)), ("fix", f)]));
                    }
                }
                let bottom_p = op["params"].get("bottom");
                let low = jv::nullish(bottom_p) || jv::n(&op["params"], "bottom") < floor;
                if op_group(&ty) == Some("mill") && ty != "drill" && ty != "bore" && ty != "threadmill" && low {
                    let mut o2 = op.clone();
                    jv::set(&mut o2["params"], "bottom", jv::num(floor));
                    jv::set(&mut o2["params"], "bottomOff", jv::num(0.0));
                    opx = o2;
                }
            }
            if model.sheet && (ty == "pocket" || ty == "contour") && !jv::truthy(op.get("restOf")) && !jv::truthy(op["geo"].get("sketch")) {
                return Err(t("mfg.sk.pick_first", &[]));
            }
            if model.sheet && (!(jv::truthy(op["geo"].get("sketch")) || jv::truthy(op.get("restOf"))) || is_tilted(op.get("orient"))) {
                return Err(t("mfg.sk.needs_solid", &[]));
            }
            if !(lim.is_some() && jv::s(op, "side") == "b") && can_tilt(&ty) && is_tilted(op.get("orient")) {
                let key = orient_key(op.get("orient"));
                if !tilted.iter().any(|x| x.0 == key) {
                    let tm = Rc::new(machine_model(regen, &setup, op.get("orient"), "a")?);
                    let s2 = opts.sim_for.and_then(|f| f(Rc::clone(&tm)));
                    tilted.push((key.clone(), tm, s2));
                }
                let e = tilted.iter().find(|x| x.0 == key).ok_or("tilted")?;
                m = Rc::clone(&e.1);
                sm = e.2.clone();
                let ov = op.get("orient").cloned().unwrap_or(Value::Null);
                let q: Vec<Value> = e.1.q.iter().map(|r| jv::nums(r)).collect();
                frame = Some(jv::obj(vec![
                    (
                        "orient",
                        jv::obj(vec![
                            ("tilt", ov.get("tilt").cloned().unwrap_or(Value::Null)),
                            ("turn", ov.get("turn").cloned().unwrap_or(Value::Null)),
                        ]),
                    ),
                    ("Q", Value::Array(q)),
                    ("key", key.into()),
                ]));
            }
            Ok(())
        })();
        if let Err(e) = setup_res {
            paths.push(jv::obj(vec![
                ("op", op.clone()),
                ("tool", tool.clone()),
                ("speeds", sp.clone()),
                ("error", e.into()),
                ("moves", Value::Array(vec![])),
                ("warnings", Value::Array(warnings.iter().map(|w| Value::String(w.clone())).collect())),
            ]));
            continue;
        }
        let mut ctx = Ctx::new(Rc::clone(&m), Rc::clone(&model), tool.clone(), sp.clone(), opx.clone(), study.clone());
        ctx.two_sided = lim.is_some();
        if frame.is_none() {
            ctx.clamp_z = clamp_z;
        }
        ctx.warnings = warnings.clone();
        ctx.fixes = fixes.clone();
        ctx.shared = std::mem::take(&mut shared);
        ctx.cell3d = opts.cell3d;
        ctx.sketches = jv::arr(regen.get("sketches")).to_vec();
        ctx.sim = sm.clone().map(|s| s as Rc<RefCell<dyn crate::cam_ctx::StockQuery>>);
        if let Some(pr) = &opts.progress {
            let pr = Rc::clone(pr);
            let idx = jv::arr(study.get("ops")).iter().position(|x| jv::strict_eq(x.get("id"), op.get("id"))).map_or(-1.0, |i| i as f64);
            let nn = js::max(1.0, n_ops as f64);
            ctx.progress = Some(Rc::new(move |f| pr((idx + f) / nn)));
        }
        let mut pa = Path::new();
        let f = op_table(&ty).or_else(|| opts.extra_ops.iter().find(|(k, _)| *k == ty).map(|(_, f)| *f));
        let ran: Result<(), String> = match f {
            None => Err(t("mfg.op.not_built", &[])),
            Some(f) => f(&opx, &mut ctx, &mut pa),
        };
        shared = std::mem::take(&mut ctx.shared);
        match ran {
            Err(e) => {
                paths.push(jv::obj(vec![
                    ("op", op.clone()),
                    ("tool", tool.clone()),
                    ("speeds", ctx.sp.clone()),
                    ("error", e.into()),
                    ("moves", Value::Array(vec![])),
                    ("warnings", Value::Array(ctx.warnings.iter().map(|w| Value::String(w.clone())).collect())),
                ]));
            }
            Ok(()) => {
                let mut res = jv::obj(vec![
                    ("op", op.clone()),
                    ("tool", tool.clone()),
                    ("speeds", ctx.sp.clone()),
                    ("moves", Value::Array(pa.moves.clone())),
                    ("warnings", Value::Array(ctx.warnings.iter().map(|w| Value::String(w.clone())).collect())),
                    ("info", ctx.info.clone()),
                ]);
                if !ctx.fixes.is_empty() {
                    jv::set(&mut res, "fixes", Value::Array(ctx.fixes.clone()));
                }
                if let Some(k) = &ctx.path_kind {
                    jv::set(&mut res, "kind", k.clone().into());
                }
                if let Some(fr) = frame.clone().or_else(|| ctx.frame.clone()) {
                    jv::set(&mut res, "frame", fr);
                }
                if let Some(tp) = &ctx.tip {
                    jv::set(&mut res, "tip", tp.clone());
                }
                let kind_multi = jv::s(&res, "kind") == "multi" || res.get("frame").is_some_and(|f| jv::truthy(f.get("Q")));
                if !jv::arr(res.get("moves")).is_empty() && kind_multi {
                    if let Some(why) = kin_problem(&res, &setup["machine"]) {
                        let mut w: Vec<Value> = jv::arr(res.get("warnings")).to_vec();
                        w.push(Value::String(why));
                        jv::set(&mut res, "warnings", Value::Array(w));
                    }
                }
                if let Some(b) = &ctx.breaks {
                    jv::set(&mut res, "breaks", b.clone());
                }
                if ctx.no_sim {
                    jv::set(&mut res, "noSim", Value::Bool(true));
                }
                if let Some(sr) = &ctx.sim_result {
                    jv::set(&mut res, "sim", sr.clone());
                } else {
                    check_and_run(&mut res, &m, if ctx.no_sim { None } else { sm.as_ref() }, &mut before)?;
                }
                paths.push(res);
            }
        }
    }
    let mut stock = model.stock.clone();
    let mut one = None;
    if let (Some(places), Some(plate)) = (&model.places, &model.plate) {
        paths = place_sections(&paths, places, model.order.as_deref().unwrap_or(""));
        one = Some(stock.clone());
        stock = plate.clone();
    }
    if !model.sheet {
        let fixtures: Vec<Value> = jv::arr(setup.get("fixtures")).to_vec();
        let refused = fixture_refusal(study);
        check_program_fixtures(&mut paths, &fixtures, model.origin, refused, &|p, start| {
            segments(std::slice::from_ref(p), start).unwrap_or_default()
        });
    }
    Ok(Program { model, paths, setup, tools, tilted, lathe: shared.lathe.clone(), side_b, stock, one })
}

/// `checkAndRun(res, m, sm)`: simulate the operation and check its shank and holder against the part.
fn check_and_run(
    res: &mut Value,
    m: &Rc<Model>,
    sm: Option<&SharedSim>,
    before: &mut Option<(Value, Rc<Model>, Value)>,
) -> Result<(), String> {
    let kind = op_group(jv::s(&res["op"], "type"));
    let last = before.take();
    if kind != Some("mill") && kind != Some("multi") {
        if let Some(s) = sm {
            let r = s.borrow_mut().run(res, None, None)?;
            jv::set(res, "sim", run_value(&r));
        }
        return Ok(());
    }
    let mut tl = res["tool"].clone();
    if jv::s(&tl, "kind") == "threadmill" && jv::truthy(tl.get("holder")) && tl["holder"].get("shankD").is_some_and(|v| v.is_null()) {
        let d = jv::n(&tl, "d");
        jv::set(&mut tl["holder"], "shankD", jv::num(0.65 * d));
    }
    let tilted = kind == Some("multi") || res.get("frame").is_some_and(|f| jv::truthy(f.get("Q")));
    let has_moves = !jv::arr(res.get("moves")).is_empty();
    let segs: Option<Vec<Value>> = if jv::truthy(tl.get("holder")) && !tilted && has_moves {
        let start = match &last {
            Some((id, lm, at)) if jv::strict_eq(Some(id), tl.get("id")) && Rc::ptr_eq(lm, m) => Some(at.clone()),
            _ => None,
        };
        Some(segments(std::slice::from_ref(res), start.as_ref())?)
    } else {
        None
    };
    let hm = holder_model(m);
    let snap: Option<StockSim> = sm.map(|s| {
        let s = s.borrow();
        StockSim::new(s.nx, s.ny, s.x0, s.y0, s.cell, s.z.clone())
    });
    let mut check = segs.as_ref().map(|sg| create_check(&tl, &hm, snap.as_ref(), sg, None));
    if let Some(s) = sm {
        let mut after_fn = |_s: &Value| {};
        let w = match (&mut check, &segs) {
            (Some(_), Some(sg)) => Some((sg.clone(), ())),
            _ => None,
        };
        let r = if let (Some(c), Some((sg, _))) = (check.as_mut(), w) {
            let mut cb = |s: &Value| c.step(s);
            s.borrow_mut().run(res, None, Some(Watch { segs: &sg, after: &mut cb }))?
        } else {
            s.borrow_mut().run(res, None, Some(Watch { segs: &[], after: &mut after_fn }))?
        };
        jv::set(res, "sim", run_value(&r));
    } else if let (Some(c), Some(sg)) = (check.as_mut(), &segs) {
        for s in sg {
            c.step(s);
        }
    }
    if let Some(c) = &check {
        let h = c.done();
        let base = jv::arr(res.get("warnings")).len();
        let mut w: Vec<Value> = jv::arr(res.get("warnings")).to_vec();
        w.extend(holder_warnings(&h).into_iter().map(Value::String));
        jv::set(res, "warnings", Value::Array(w));
        let sf = crate::cam_fixes::stickout_fix(Some(&tl), &h);
        if let Some(sf) = sf {
            if jv::s(&h, "status") == "hit" {
                let mut fx: Vec<Value> = jv::arr(res.get("fixes")).to_vec();
                fx.push(jv::obj(vec![("at", jv::unum(base)), ("fix", sf)]));
                jv::set(res, "fixes", Value::Array(fx));
            }
        }
        jv::set(res, "holder", h);
    } else if !jv::truthy(tl.get("holder")) {
        jv::set(res, "holder", jv::obj(vec![("status", "none".into())]));
    } else if tilted {
        jv::set(res, "holder", jv::obj(vec![("status", "unchecked".into()), ("reason", "tilted".into())]));
        let mut w: Vec<Value> = jv::arr(res.get("warnings")).to_vec();
        w.push(Value::String(t("mfg.holder.tilted", &[])));
        jv::set(res, "warnings", Value::Array(w));
    }
    if !tilted {
        if let Some(sg) = &segs {
            if let Some(l) = sg.last() {
                *before = Some((tl.get("id").cloned().unwrap_or(Value::Null), Rc::clone(m), l.get("b").cloned().unwrap_or(Value::Null)));
            }
        }
    }
    Ok(())
}

/// `new Sim(model, {cell})` for a model (what the worker does).
pub fn new_sim(model: &Rc<Model>, cell: f64) -> Result<SharedSim, String> {
    Ok(Rc::new(RefCell::new(Sim::new(model.sim_model(), SimOpts { cell, ..SimOpts::default() })?)))
}
