//! cam-worker.js (0.17.0): the Manufacture workspace's compute op `camProgram({study, regen, cell})`: every operation's toolpath
//! with the stock simulated after each one, then the summary, the cycle time and the Z-map as a mesh. With a pattern the whole
//! plate is simulated, every copy in program order; with two sides the stock side A left is turned over and side B's cuts are
//! shown on it.
//!
//! Spec gaps against the JS: the progress callback (`ctx.progress`) and the buffer transfer (`ctx.transfer`) are not here (the
//! caller owns the returned meshes); an error a path simulation throws in the JS (a `TypeError`) comes back as an error text.

use crate::cam::{effective_setup, pattern_refusal, read_study};
use crate::cam_model::{Model, machine_model};
use crate::cam_pattern::{place_problems, placed_cell, placed_height_at, placed_model};
use crate::cam_program::{GenOpts, SharedSim, generate_program, new_sim, run_value};
use crate::cam_sim::{Mesh, both_sides, cycle_time};
use crate::cam_zmap::{Sim, SimModel, SimOpts, SimStock};
use crate::{js, jv};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// What `camProgram` answers: the plain data, and the Z-map meshes (`positions`, `indices`, `colors`).
pub struct CamProgramResult {
    pub value: Value,
    pub zmap: Mesh,
    /// With two sides: side A alone (`zmap` is then both sides).
    pub zmap_a: Option<Mesh>,
}

fn truthy(v: Option<&Value>) -> bool {
    jv::truthy(v)
}

fn report_value(r: &crate::cam_zmap::Report) -> Value {
    json!({"remaining": jv::num(r.remaining), "maxLeft": jv::num(r.max_left), "gouges": r.gouges, "deepest": jv::num(r.deepest), "cell": jv::num(r.cell),
        "nx": r.nx, "ny": r.ny, "tolV": jv::num(r.tol_v), "tolLat": jv::num(r.tol_lat), "volume": jv::num(r.volume)})
}

fn num_of(v: Option<&Value>) -> f64 {
    jv::as_num(v).unwrap_or(f64::NAN)
}

/// `p.tool ? p.tool.id : null`: the id of a tool object (undefined, so left out, for anything else).
fn tool_id(p: &Value) -> Option<Value> {
    match p.get("tool").filter(|t| truthy(Some(t))) {
        Some(t) => t.get("id").cloned(),
        None => Some(Value::Null),
    }
}

fn or_null(v: Option<&Value>) -> Value {
    if truthy(v) { v.cloned().unwrap_or(Value::Null) } else { Value::Null }
}

fn path_entry(p: &Value) -> Value {
    let mut o = json!({"op": p.get("op").and_then(|o| o.get("id")).cloned().unwrap_or(Value::Null)});
    if let Some(t) = tool_id(p) {
        jv::set(&mut o, "tool", t);
    }
    jv::set(&mut o, "speeds", or_null(p.get("speeds")));
    jv::set(&mut o, "moves", p.get("moves").cloned().unwrap_or(Value::Null));
    jv::set(&mut o, "warnings", if truthy(p.get("warnings")) { p["warnings"].clone() } else { json!([]) });
    if truthy(p.get("fixes")) {
        jv::set(&mut o, "fixes", p["fixes"].clone());
    }
    jv::set(&mut o, "info", if truthy(p.get("info")) { p["info"].clone() } else { json!({}) });
    jv::set(&mut o, "error", or_null(p.get("error")));
    jv::set(&mut o, "suppressed", json!(truthy(p.get("suppressed"))));
    jv::set(&mut o, "sim", or_null(p.get("sim")));
    if truthy(p.get("place")) {
        jv::set(&mut o, "place", p["place"].clone());
    }
    if truthy(p.get("copy")) {
        jv::set(&mut o, "copy", json!(true));
    }
    jv::set(&mut o, "kind", or_null(p.get("kind")));
    if truthy(p.get("holder")) {
        jv::set(&mut o, "holder", p["holder"].clone());
    }
    if truthy(p.get("fixture")) {
        jv::set(&mut o, "fixture", p["fixture"].clone());
    }
    jv::set(&mut o, "frame", or_null(p.get("frame")));
    jv::set(&mut o, "tip", or_null(p.get("tip")));
    if jv::is_str(p.get("kind"), "manual") {
        if let Some(n) = p.get("name") {
            jv::set(&mut o, "name", n.clone());
        }
        if let Some(l) = p.get("lines") {
            jv::set(&mut o, "lines", l.clone());
        }
    }
    o
}

fn side_b_path(setup: &Value, p: &Value) -> bool {
    truthy(setup.get("sides")) && jv::is_str(p.get("op").and_then(|o| o.get("side")), "b")
}

/// `camProgram({study, regen, cell})`.
pub fn cam_program(study: &Value, regen: &Value, cell: f64) -> Result<CamProgramResult, String> {
    let st = read_study(Some(study))?;
    let setup_eff = effective_setup(&st);
    let model: Rc<Model> = Rc::new(machine_model(regen, &setup_eff, None, "a")?);
    let mut sim: SharedSim = new_sim(&model, cell)?;
    let sim_for = move |m: Rc<Model>| new_sim(&m, cell).ok();
    let prog = generate_program(
        &st,
        regen,
        &GenOpts { sim: Some(Rc::clone(&sim)), model: Some(Rc::clone(&model)), sim_for: Some(&sim_for), ..GenOpts::default() },
    )?;
    let mut paths: Vec<Value> = prog.paths.clone();
    let setup = st.get("setup").cloned().unwrap_or(Value::Null);
    let mut pattern: Option<Value> = None;
    if let (Some(places), Some(plate)) = (&model.places, &model.plate) {
        let mv = model.as_value();
        let pv = placed_model(&mv);
        let g = |k: &str, i: usize| num_of(jv::arr(pv.get("box").and_then(|b| b.get(k))).get(i));
        let (one_cell, tol_lat) = {
            let s = sim.borrow();
            (s.cell, s.tol_lat)
        };
        let plate_v = plate.to_value();
        let me = Rc::clone(&model);
        let pv2 = pv.clone();
        let sm = Rc::new(SimModel {
            stock: SimStock {
                kind: plate.kind.clone(),
                min: plate.min,
                max: plate.max,
                c: plate.c.unwrap_or([0.0, 0.0]),
                r: plate.r.unwrap_or(0.0),
            },
            box_min: [g("min", 0), g("min", 1), g("min", 2)],
            box_max: [g("max", 0), g("max", 1), g("max", 2)],
            height_at: Box::new(move |x, y| placed_height_at(&pv2, &|u, v| me.height_at(u, v), x, y)),
        });
        let mut all = Sim::new(sm, SimOpts { cell: placed_cell(&plate_v, one_cell), tol_lat: Some(tol_lat), ..SimOpts::default() })?;
        let mut done: HashMap<String, usize> = HashMap::new();
        for i in 0..paths.len() {
            if truthy(paths[i].get("sim")) {
                jv::set(&mut paths[i], "sim", Value::Null);
            }
            let p = paths[i].clone();
            if jv::arr(p.get("moves")).is_empty() || truthy(p.get("error")) || jv::is_str(p.get("kind"), "probe") || truthy(p.get("noSim"))
            {
                continue;
            }
            let r = all.run(&p, None, None).map_err(|e| format!("{e:?}"))?;
            let key = js::str_of(p.get("op").and_then(|o| o.get("id")));
            match done.get(&key).copied() {
                None => {
                    jv::set(&mut paths[i], "sim", run_value(&r));
                    done.insert(key, i);
                }
                Some(fi) => {
                    let rv = run_value(&r);
                    let first = paths[fi].get_mut("sim").ok_or("the first section has no result")?;
                    for k in ["removed", "gouges", "rapidCuts"] {
                        let sum = num_of(first.get(k)) + num_of(rv.get(k));
                        jv::set(first, k, jv::num(sum));
                    }
                    for k in ["at", "rapidAt"] {
                        let mut cur = first.get(k).and_then(Value::as_array).cloned().ok_or("Cannot read properties of undefined")?;
                        let room = 50usize.saturating_sub(cur.len());
                        cur.extend(jv::arr(rv.get(k)).iter().take(room).cloned());
                        jv::set(first, k, Value::Array(cur));
                    }
                }
            }
        }
        let (outside, overlap) = place_problems(&mv["box"], &plate_v, places);
        let mut pat = json!({"places": places, "order": model.order.clone().map_or(Value::Null, Value::String), "cell": jv::num(all.cell),
            "outside": outside.iter().map(|x| jv::num(*x)).collect::<Vec<_>>(), "overlap": overlap});
        if overlap {
            let dia = paths
                .iter()
                .filter(|p| truthy(p.get("tool")) && !jv::arr(p.get("moves")).is_empty())
                .fold(0.0, |m, p| js::max(m, num_of(p["tool"].get("d"))));
            if let Some(f) = crate::cam_fixes::spacing_fix(setup.get("pattern"), Some(&mv["box"]), dia) {
                jv::set(&mut pat, "fix", f);
            }
        }
        pattern = Some(pat);
        sim = Rc::new(RefCell::new(all));
    }
    let mut report = report_value(&sim.borrow_mut().report());
    let prog_value = json!({"paths": paths, "setup": setup, "tools": prog.tools});
    let mut time = cycle_time(&prog_value, &setup).map_err(|e| format!("{e:?}"))?;
    let (nx, ny) = {
        let s = sim.borrow();
        (s.nx, s.ny)
    };
    let step = js::max(1.0, js::round(js::max(nx as f64, ny as f64) / 400.0)) as usize;
    let mut zmap = sim.borrow_mut().to_mesh(step, !model.sheet, 1.0);
    let mut zmap_a: Option<Mesh> = None;
    let sd = if model.sheet { None } else { setup.get("sides").filter(|s| truthy(Some(s))).cloned() };
    let mut sim_b: Option<SharedSim> = None;
    if let Some(sd) = &sd {
        let about = js::str_of(sd.get("about"));
        let b: SharedSim = match &prog.side_b {
            Some((_, Some(s))) => Rc::clone(s),
            _ => {
                let mb = Rc::new(machine_model(regen, &setup, None, "b")?);
                Rc::new(RefCell::new(sim.borrow().turned_sim(mb.sim_model(), &about)?))
            }
        };
        let ga = sim.borrow_mut().grid();
        let gb = b.borrow_mut().grid();
        let both = both_sides(&ga, &gb, &about);
        zmap_a = Some(zmap);
        zmap = both.mesh(&ga, step, true, 1.0);
        jv::set(&mut report, "remaining", jv::num(both.remaining));
        jv::set(&mut report, "maxLeft", jv::num(both.max_left));
        jv::set(&mut report, "volume", jv::num(both.volume));
        jv::set(&mut report, "through", json!(both.empty));
        let on_a: Vec<Value> = paths.iter().filter(|p| !jv::is_str(p.get("op").and_then(|o| o.get("side")), "b")).cloned().collect();
        let on_a_value = json!({"paths": on_a, "setup": setup, "tools": prog.tools});
        let time_a = cycle_time(&on_a_value, &setup).map_err(|e| format!("{e:?}"))?;
        let sec_a = num_of(time_a.get("seconds"));
        let sec_all = num_of(time.get("seconds"));
        jv::set(&mut time, "sides", json!({"a": jv::num(sec_a), "b": jv::num(sec_all - sec_a)}));
        if truthy(time.get("plain")) {
            let pa = if time_a.get("plain").is_some_and(|x| !x.is_null()) { num_of(time_a.get("plain")) } else { sec_a };
            let plain = num_of(time.get("plain"));
            jv::set(&mut time, "plainSides", json!({"a": jv::num(pa), "b": jv::num(plain - pa)}));
        }
        sim_b = Some(b);
    }
    let mut gouges: Vec<Value> = Vec::new();
    let sim_of = |p: &Value| -> Option<Value> { p.get("sim").filter(|s| truthy(Some(s))).cloned() };
    for p in &paths {
        if let Some(s) = sim_of(p) {
            if !truthy(p.get("frame")) && !truthy(p.get("kind")) && !side_b_path(&setup, p) {
                gouges.extend(jv::arr(s.get("at")).iter().cloned());
            }
        }
    }
    for p in &paths {
        if let Some(s) = sim_of(p) {
            if truthy(p.get("frame")) || truthy(p.get("kind")) || side_b_path(&setup, p) {
                let g = num_of(report.get("gouges")) + if truthy(s.get("gouges")) { num_of(s.get("gouges")) } else { 0.0 };
                jv::set(&mut report, "gouges", jv::num(g));
                let rc = (if truthy(report.get("rapidCuts")) { num_of(report.get("rapidCuts")) } else { 0.0 })
                    + if truthy(s.get("rapidCuts")) { num_of(s.get("rapidCuts")) } else { 0.0 };
                jv::set(&mut report, "rapidCuts", jv::num(rc));
            }
        }
    }
    if let (Some(sb), Some(sd)) = (&sim_b, &sd) {
        let (mn, mx) = (model.stock.min, model.stock.max);
        let about = js::str_of(sd.get("about"));
        for p in &paths {
            if let Some(s) = sim_of(p) {
                if !truthy(p.get("frame")) && !truthy(p.get("kind")) && jv::is_str(p.get("op").and_then(|o| o.get("side")), "b") {
                    for a in jv::arr(s.get("at")) {
                        let g = |k: usize| num_of(jv::arr(Some(a)).get(k));
                        let x = if about == "y" { mn[0] + mx[0] - g(0) } else { g(0) };
                        let y = if about == "x" { mn[1] + mx[1] - g(1) } else { g(1) };
                        gouges.push(json!([jv::num(x), jv::num(y), jv::num(g(2)), "b"]));
                    }
                }
            }
        }
        let mut of_b = 0.0;
        for p in &paths {
            if let Some(s) = sim_of(p) {
                if jv::is_str(p.get("op").and_then(|o| o.get("side")), "b") {
                    of_b += if truthy(s.get("gouges")) { num_of(s.get("gouges")) } else { 0.0 };
                }
            }
        }
        let gouge_a = num_of(report.get("gouges")) - of_b;
        jv::set(&mut report, "sides", json!({"a": jv::num(gouge_a), "b": jv::num(of_b)}));
        let deep = js::max(num_of(report.get("deepest")), sb.borrow_mut().report().deepest);
        jv::set(&mut report, "deepest", jv::num(deep));
    }
    let mut out = json!({"paths": paths.iter().map(path_entry).collect::<Vec<_>>(), "report": report, "time": time});
    jv::set(
        &mut out,
        "stock",
        if model.places.is_some() { model.plate.as_ref().map_or(Value::Null, |p| p.to_value()) } else { model.stock.to_value() },
    );
    jv::set(&mut out, "partBox", if model.places.is_some() || model.sheet { Value::Null } else { model.as_value()["box"].clone() });
    if let Some(p) = pattern {
        jv::set(&mut out, "pattern", p);
    }
    if truthy(setup.get("pattern")) && model.places.is_none() {
        jv::set(&mut out, "patternRefused", pattern_refusal(&st).map_or(Value::Null, |s| json!(s)));
    }
    jv::set(&mut out, "origin", jv::pt3(model.origin));
    jv::set(&mut out, "axis", json!(model.axis));
    jv::set(&mut out, "gouges", Value::Array(gouges));
    jv::set(&mut out, "sheet", json!(model.sheet));
    jv::set(&mut out, "frame", json!({"x": jv::pt3(model.frame.0), "y": jv::pt3(model.frame.1), "z": jv::pt3(model.frame.2)}));
    Ok(CamProgramResult { value: out, zmap, zmap_a })
}
