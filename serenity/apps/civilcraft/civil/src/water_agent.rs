//! water-agent.js (0.17.0, 0.8 LC.16): the Water mains tools for AI assistants and scripts — `water_describe`, `water_build`, `water_solve`,
//! `water_fire_flow`, `water_inp`, `water_fittings`, `water_fitting_add`. [`water_tool_defs`] holds the definitions exactly as `waterTools(app)`
//! makes them (generated from the JavaScript, text unchanged; they do not depend on the project's units) and [`run`] the runs, on a [`Project`].
//! The host's side of the JS `app` is two closures: `ground_at(x, y)` (`app.groundAt`, the existing ground or null) and the caller's own
//! "something changed" notice after an edit (`app.changed`): `run` returns the result and the caller redraws.

use serde_json::{Value, json};

use crate::js::{arr, jnum, round, truthy};
use crate::project::Project;
use crate::water::{clean_water, empty_water, fire_flow, read_inp, solve, write_inp};
use crate::water_objects::{FITTING_KINDS, layout, schedule};

/// `waterTools(app)` without the runs: the seven definitions in the order the JS gives them.
pub fn water_tool_defs() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("water_agent_tools.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

const AID: &str = "A calculation aid, not a stamped design: an engineer checks every result.";

/// `r3(v)`: rounded to 1e-3, null when not a finite number.
fn r3(v: Option<&Value>) -> Value {
    match v.and_then(Value::as_f64) {
        Some(x) if x.is_finite() => jnum(round(x * 1000.0) / 1000.0),
        _ => Value::Null,
    }
}

fn unit_of(p: &Project) -> &'static str {
    if p.state.get("units").and_then(Value::as_str) == Some("m") { "m" } else { "ft" }
}

fn units_obj(u: &str) -> Value {
    if u == "m" {
        json!({ "length": "m", "diameter": "mm", "flow": "L/s", "pressure": "kPa" })
    } else {
        json!({ "length": "ft", "diameter": "in", "flow": "gpm", "pressure": "psi" })
    }
}

/// `W()`: the project's water network, or an empty one.
fn water_of(p: &Project) -> Value {
    match p.state.get("water") {
        Some(w) if truthy(Some(w)) => w.clone(),
        _ => empty_water(unit_of(p)),
    }
}

fn shape(res: &Value, u: &str) -> Value {
    let nodes: Vec<Value> = res
        .get("nodes")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(id, n)| {
                    let mut o = serde_json::Map::new();
                    o.insert("id".into(), json!(id));
                    o.insert("kind".into(), n.get("kind").cloned().unwrap_or(Value::Null));
                    o.insert("head".into(), r3(n.get("head")));
                    o.insert("pressure".into(), r3(n.get("pressure")));
                    o.insert("demand".into(), r3(n.get("demand")));
                    if n.get("inflow").is_some_and(|v| !v.is_null()) {
                        o.insert("inflow".into(), r3(n.get("inflow")));
                    }
                    Value::Object(o)
                })
                .collect()
        })
        .unwrap_or_default();
    let links: Vec<Value> = res
        .get("pipes")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(id, q)| {
                    json!({ "id": id, "kind": q.get("kind").cloned().unwrap_or(Value::Null), "flow": r3(q.get("q")), "velocity": r3(q.get("v")),
                        "headLoss": r3(q.get("hl")), "headLossPer1000": r3(q.get("hl1000")), "status": q.get("status").cloned().unwrap_or(Value::Null) })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({ "ok": res.get("ok").cloned().unwrap_or(Value::Null), "iterations": res.get("iterations").cloned().unwrap_or(Value::Null), "units": units_obj(u), "note": AID,
        "nodes": nodes, "links": links, "problems": res.get("problems").cloned().unwrap_or(Value::Null),
        "totalDemand": r3(res.get("totals").and_then(|t| t.get("demand"))) })
}

fn text_of(v: Option<&Value>) -> String {
    crate::js::string_of(v)
}

/// Run one tool of `waterTools(app)`. `ground_at(x, y)` is `app.groundAt` (None: the app has none). The `Err` text is the JS error's message.
pub fn run(name: &str, p: &mut Project, a: &Value, ground_at: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> Result<Value, String> {
    let u = unit_of(p);
    match name {
        "water_describe" => {
            let w = water_of(p);
            Ok(
                json!({ "units": units_obj(u), "settings": w.get("settings").cloned().unwrap_or(Value::Null), "nodes": w.get("nodes").cloned().unwrap_or(Value::Null),
                "links": w.get("pipes").cloned().unwrap_or(Value::Null) }),
            )
        }
        "water_build" => {
            let nodes_in = arr(a.get("nodes")).to_vec();
            let links_in = arr(a.get("links")).to_vec();
            if nodes_in.is_empty() && links_in.is_empty() {
                return Err("Give nodes, links or both.".into());
            }
            let replace = truthy(a.get("replace"));
            let w0 = water_of(p);
            let mut have: Vec<String> =
                if replace { Vec::new() } else { arr(w0.get("nodes")).iter().map(|n| text_of(n.get("id"))).collect() };
            let mut given: Vec<Value> = Vec::new();
            for n in &nodes_in {
                let mut n = n.clone();
                let id_given = n.get("id").filter(|v| truthy(Some(v))).cloned();
                let id = match id_given {
                    Some(v) => v,
                    None => json!(p.next_id("wm")),
                };
                n["id"] = id;
                given.push(n);
            }
            for n in &mut given {
                let id = text_of(n.get("id"));
                if have.contains(&id) {
                    return Err(format!("Node {id} exists already."));
                }
                have.push(id);
                if n.get("z").is_none_or(Value::is_null)
                    && let Some(g) = ground_at
                    && n.get("kind").and_then(Value::as_str) != Some("reservoir")
                {
                    let z = g(crate::js::number(n.get("x")), crate::js::number(n.get("y")));
                    n["z"] = match z {
                        Some(z) => r3(Some(&json!(z))),
                        None => Value::Null,
                    };
                }
            }
            let mut links: Vec<Value> = Vec::new();
            for l in &links_in {
                let mut l = l.clone();
                if !l.get("id").is_some_and(|v| truthy(Some(v))) {
                    l["id"] = json!(p.next_id("wm"));
                }
                if !l.get("kind").is_some_and(|v| truthy(Some(v))) {
                    l["kind"] = json!("pipe");
                }
                links.push(l);
            }
            for l in &links {
                let (la, lb) = (text_of(l.get("a")), text_of(l.get("b")));
                if !have.contains(&la) || !have.contains(&lb) {
                    return Err(format!("Link {} joins {la} and {lb}: both must be nodes (new or already there).", text_of(l.get("id"))));
                }
            }
            let (before_n, before_l) = if replace { (0, 0) } else { (arr(w0.get("nodes")).len(), arr(w0.get("pipes")).len()) };
            let (given2, links2) = (given.clone(), links.clone());
            p.change("Assistant: build water mains", &mut |s: &mut Value| {
                if !s.get("water").is_some_and(|w| truthy(Some(w))) {
                    s["water"] = empty_water(u);
                }
                let w = s["water"].clone();
                let base = if replace { empty_water(u) } else { w };
                let mut ns: Vec<Value> = arr(base.get("nodes")).to_vec();
                ns.extend(given2.iter().cloned());
                let mut ps: Vec<Value> = arr(base.get("pipes")).to_vec();
                ps.extend(links2.iter().cloned());
                let merged = clean_water(
                    Some(&json!({ "nodes": ns, "pipes": ps, "settings": base.get("settings").cloned().unwrap_or(Value::Null) })),
                    u,
                );
                s["water"] = merged;
            });
            let now = water_of(p);
            let (nn, nl) = (arr(now.get("nodes")).len(), arr(now.get("pipes")).len());
            let (dn, dl) = (nn.saturating_sub(before_n), nl.saturating_sub(before_l));
            let dropped =
                |given: usize, made: usize| -> i64 { i64::try_from(given).unwrap_or(0).saturating_sub(i64::try_from(made).unwrap_or(0)) };
            Ok(json!({ "nodes": dn, "links": dl, "droppedNodes": dropped(given.len(), dn), "droppedLinks": dropped(links.len(), dl) }))
        }
        "water_solve" => {
            let w = water_of(p);
            if arr(w.get("nodes")).is_empty() || arr(w.get("pipes")).is_empty() {
                return Err("No water network yet. Use water_build.".into());
            }
            let mult = a.get("demandMultiplier").filter(|v| !v.is_null()).cloned().unwrap_or(json!(1));
            Ok(shape(&solve(&w, u, &json!({ "mult": mult })), u))
        }
        "water_fire_flow" => {
            let w = water_of(p);
            let node = text_of(a.get("node"));
            let f = fire_flow(
                &w,
                u,
                &node,
                &json!({ "flow": a.get("flow").cloned().unwrap_or(Value::Null), "residual": a.get("residual").cloned().unwrap_or(Value::Null) }),
            );
            if f.get("error").is_some_and(|v| truthy(Some(v))) {
                return Err(format!("Fire flow is drawn at a junction: {node} is not one."));
            }
            let at_flow = match f.get("atFlow").filter(|v| v.is_object()) {
                Some(af) => {
                    json!({ "flow": a.get("flow").cloned().unwrap_or(Value::Null), "nodePressure": r3(af.get("nodePressure")), "minPressure": r3(af.get("minPressure")),
                    "at": af.get("at").cloned().unwrap_or(Value::Null), "problems": af.get("problems").cloned().unwrap_or(Value::Null) })
                }
                None => f.get("atFlow").cloned().unwrap_or(Value::Null),
            };
            let available = match f.get("available") {
                Some(v) if !v.is_null() => r3(Some(v)),
                _ => Value::Null,
            };
            Ok(
                json!({ "units": units_obj(u), "note": AID, "residual": f.get("residual").cloned().unwrap_or(Value::Null), "basePressureMin": r3(f.get("base")),
                "available": available, "atFlow": at_flow }),
            )
        }
        "water_inp" => match a.get("text").filter(|v| !v.is_null()) {
            None => {
                let w = water_of(p);
                if arr(w.get("nodes")).is_empty() {
                    return Err("No water network yet.".into());
                }
                Ok(json!({ "text": write_inp(&w, u), "units": units_obj(u) }))
            }
            Some(t) => {
                let r = read_inp(&crate::js::to_js_string(t));
                let Some(water) = r.get("water").filter(|v| !v.is_null()).cloned() else {
                    let notes: Vec<String> = arr(r.get("notes")).iter().map(|n| crate::js::to_js_string(n)).collect();
                    return Err(format!("Could not read it: {}", notes.join(", ")));
                };
                let ru = r.get("units").and_then(Value::as_str).unwrap_or("");
                if ru != u {
                    return Err(format!(
                        "The file is in {} units and this project is in {u}.",
                        if ru == "m" { "SI (LPS)" } else { "US (GPM)" }
                    ));
                }
                let w2 = water.clone();
                p.change("Assistant: read EPANET text", &mut |s: &mut Value| {
                    s["water"] = w2.clone();
                });
                Ok(
                    json!({ "nodes": arr(water.get("nodes")).len(), "links": arr(water.get("pipes")).len(), "notes": r.get("notes").cloned().unwrap_or(json!([])) }),
                )
            }
        },
        "water_fittings" => {
            let w = water_of(p);
            if arr(w.get("nodes")).is_empty() {
                return Err("No water network yet. Use water_build.".into());
            }
            let l = layout(&w, u, None, ground_at);
            let sch = schedule(l.get("fixtures").unwrap_or(&Value::Null), l.get("pipes").unwrap_or(&Value::Null), u);
            let fixtures: Vec<Value> = arr(l.get("fixtures"))
                .iter()
                .map(|f| {
                    let mut o = serde_json::Map::new();
                    o.insert("id".into(), f.get("id").cloned().unwrap_or(Value::Null));
                    o.insert("kind".into(), f.get("kind").cloned().unwrap_or(Value::Null));
                    o.insert("source".into(), f.get("source").cloned().unwrap_or(Value::Null));
                    o.insert("x".into(), r3(f.get("x")));
                    o.insert("y".into(), r3(f.get("y")));
                    o.insert("depthLevel".into(), if f.get("z").is_none_or(Value::is_null) { Value::Null } else { r3(f.get("z")) });
                    o.insert("size".into(), f.get("dia").filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null));
                    if f.get("angle").is_some_and(|v| !v.is_null()) {
                        o.insert("angleDegrees".into(), f.get("angle").cloned().unwrap_or(Value::Null));
                    }
                    o.insert("on".into(), f.get("host").cloned().unwrap_or(Value::Null));
                    Value::Object(o)
                })
                .collect();
            Ok(
                json!({ "note": format!("{AID} The derived fittings are what the layout implies, not a bill of quantities."), "units": units_obj(u),
                "cover": l.get("cover").cloned().unwrap_or(Value::Null), "fixtures": fixtures, "schedule": sch }),
            )
        }
        "water_fitting_add" => {
            let w = water_of(p);
            let node = a.get("node").filter(|v| truthy(Some(v))).map(|v| crate::js::to_js_string(v));
            let pipe = a.get("pipe").filter(|v| truthy(Some(v))).map(|v| crate::js::to_js_string(v));
            let host = if let Some(n) = &node {
                json!({ "node": n })
            } else if let Some(pp) = &pipe {
                json!({ "pipe": pp, "t": a.get("t").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0.5)) })
            } else {
                return Err("Say where: node or pipe.".into());
            };
            if let Some(n) = &node
                && !arr(w.get("nodes")).iter().any(|x| text_of(x.get("id")) == *n)
            {
                return Err(format!("There is no node {n}."));
            }
            if let Some(pp) = &pipe
                && !arr(w.get("pipes")).iter().any(|x| text_of(x.get("id")) == *pp)
            {
                return Err(format!("There is no main {pp}."));
            }
            let kind = text_of(a.get("kind"));
            if kind == "hydrant" && host.get("node").is_none() {
                return Err("A hydrant stands on a junction: give node.".into());
            }
            let id = p.next_id("wf");
            let nm: String = a
                .get("name")
                .filter(|v| truthy(Some(v)))
                .map(|v| crate::js::to_js_string(v))
                .unwrap_or_default()
                .chars()
                .take(60)
                .collect();
            let rec = json!({ "id": id, "kind": kind, "host": host, "name": nm, "note": "" });
            p.change(&format!("Assistant: place a {kind}"), &mut |s: &mut Value| {
                if !s.get("water").is_some_and(|w| truthy(Some(w))) {
                    s["water"] = empty_water(u);
                }
                if !s["water"].get("fittings").is_some_and(|f| truthy(Some(f))) {
                    s["water"]["fittings"] = json!([]);
                }
                if let Some(f) = s["water"]["fittings"].as_array_mut() {
                    f.push(rec.clone());
                }
            });
            Ok(json!({ "fitting": id }))
        }
        other => Err(format!("No tool {other}.")),
    }
}

/// The kinds `water_fitting_add` takes (`FITTING_KINDS`), for a caller that checks the schema.
pub fn fitting_kinds() -> &'static [&'static str] {
    &FITTING_KINDS
}
