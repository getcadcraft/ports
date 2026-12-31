//! geo-agent.js (0.17.0, 0.8 EG.9/10/11/27/28 CV.1): the CivilCraft tools for geotechnical, road, survey adjustment, mining, telecom and rail
//! work. [`geo_tool_defs`] holds the seventeen definitions as `geoTools(app)` makes them (generated from the JavaScript, text unchanged) and
//! [`run`] the runs of the tools that stand on code in this crate: `geo_list`, `geo_save`, `soil_profile`, `slope_stability`, `settlement_run`,
//! `junction_run`, `stripe_run`, `adjust_run`, `pit_run`, `link_run`, `coverage_run`, `turnout_run`, `clearance_run`, `traverse_run` and
//! `geo_drawing`. Not here: `collector_read` (collector.js lives in `cc-io-civil`) and `rail_line`
//! (the project's `railChecks` / `railClearance`); [`run`] refuses those two with a plain error naming what is missing.
//! A value the JS leaves `undefined` (it is dropped from the JSON the assistant gets) is `null` here, as in the oracle's own encoding.

use serde_json::{Map, Value, json};

use crate::geo_run::{run_clearance, run_drawing, run_junction, run_net, run_profile, run_settlement, run_slope, run_stripe, run_turnout};
use crate::geo_run_pit_link::{run_cover, run_link, run_pit};
use crate::intersection::P;
use crate::js::{arr, jnum, number, round, to_js_string, truthy};
pub use crate::massopt_agent::ToolErr;
use crate::massopt_agent::err;
use crate::project::Project;

/// `geoTools(app)` without the runs: the seventeen definitions in the order the JS gives them.
pub fn geo_tool_defs() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("geo_agent_tools.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

const AID: &str = "A calculation aid, not a stamped design: an engineer checks every result.";

/// `r3(v)`: rounded to 1e-3; 'infinite' for +Infinity; null for anything else that is not a finite number.
fn r3(v: Option<&Value>) -> Value {
    match v {
        Some(Value::String(s)) if s == "$Inf" => json!("infinite"),
        Some(Value::Number(n)) => match n.as_f64() {
            Some(x) if x.is_finite() => jnum(round(x * 1000.0) / 1000.0),
            _ => Value::Null,
        },
        _ => Value::Null,
    }
}
fn r3f(x: f64) -> Value {
    if x == f64::INFINITY {
        json!("infinite")
    } else if x.is_finite() {
        jnum(round(x * 1000.0) / 1000.0)
    } else {
        Value::Null
    }
}
fn nf(v: Option<&Value>) -> f64 {
    number(v)
}

/// `codes(ps)`: `code` plus ` value` (through r3) when the problem has one.
fn codes(ps: Option<&Value>) -> Vec<String> {
    arr(ps)
        .iter()
        .map(|p| {
            let code = to_js_string(p.get("code").unwrap_or(&Value::Null));
            match p.get("value") {
                Some(v) => format!("{code} {}", to_js_string(&r3(Some(v)))),
                None => code,
            }
        })
        .collect()
}

fn units_of(p: &Project) -> &'static str {
    if p.state.get("units").and_then(Value::as_str) == Some("m") { "m" } else { "ft" }
}
fn k_of(u: &str) -> f64 {
    if u == "m" { 1.0 } else { 1.0 / 0.3048 }
}
fn geo_of(p: &Project) -> Value {
    match p.state.get("geo") {
        Some(g) if truthy(Some(g)) => g.clone(),
        _ => json!({}),
    }
}

/// `find(col, id, what)`.
fn find(geo: &Value, col: &str, id: Option<&Value>, what: &str) -> Result<Value, ToolErr> {
    let hit = arr(geo.get(col)).iter().find(|x| x.get("id").is_some() && x.get("id") == id).cloned();
    hit.ok_or_else(|| {
        err("not_found", &format!("There is no {what} with id {}.", crate::js::string_of(id)), &["Call geo_list to see the saved ids."])
    })
}

/// `lineOf(a)`: the polyline given, else the alignment's, in project units.
fn line_of(p: &mut Project, polyline: Option<&Value>, alignment: Option<&Value>) -> Result<Vec<P>, ToolErr> {
    if let Some(pl) = polyline.filter(|v| truthy(Some(v))) {
        return Ok(crate::geo_run::line_from_json(Some(pl)));
    }
    let u = units_of(p);
    let al = arr(p.state.get("alignments")).iter().find(|x| x.get("id").is_some() && x.get("id") == alignment).cloned();
    let Some(al) = al else {
        return Err(err(
            "not_found",
            "There is no alignment with that id and no polyline was given.",
            &["Call alignment_list for the ids.", "Or pass polyline with at least two points."],
        ));
    };
    let seg = if u == "m" { 5.0 } else { 15.0 };
    Ok(p.alignment(&al).polyline(seg, std::f64::consts::PI / 360.0).into_iter().map(|(x, y, _)| P { x, y }).collect())
}

fn xy_r3(v: Option<&Value>) -> (Value, Value) {
    (r3(v.and_then(|q| q.get("x"))), r3(v.and_then(|q| q.get("y"))))
}

fn missing(what: &str) -> ToolErr {
    ToolErr { code: None, message: format!("{what} is not ported to the Rust tree yet."), next: Vec::new(), retry: "never" }
}

/// Run one tool of `geoTools(app)` on the project; `Err` is the JS `ToolErr` (code, message, next, retry).
pub fn run(name: &str, p: &mut Project, a: &Value) -> Result<Value, ToolErr> {
    let u = units_of(p);
    let k = k_of(u);
    let geo = geo_of(p);
    match name {
        "geo_list" => {
            let want = a.get("collection").filter(|v| truthy(Some(v)));
            let mut o = Map::new();
            o.insert("note".into(), json!(AID));
            o.insert("units".into(), json!({ "length": u }));
            if let Some(g) = geo.as_object() {
                for (key, v) in g {
                    if want.is_some_and(|w| w.as_str() != Some(key.as_str())) {
                        continue;
                    }
                    let items = arr(Some(v));
                    let shaped: Value = if key == "pits" {
                        Value::Array(
                            items
                                .iter()
                                .map(|q| {
                                    let mut c = q.clone();
                                    c["samples"] = json!(arr(q.get("samples")).len());
                                    c
                                })
                                .collect(),
                        )
                    } else if key == "nets" {
                        Value::Array(
                            items
                                .iter()
                                .map(|n| {
                                    json!({ "id": n.get("id"), "name": n.get("name"),
                                    "points": n.get("points").and_then(Value::as_object).map_or(0, Map::len), "observations": arr(n.get("obs")).len() })
                                })
                                .collect(),
                        )
                    } else {
                        v.clone()
                    };
                    o.insert(key.clone(), shaped);
                }
            }
            Ok(Value::Object(o))
        }
        "geo_save" => {
            let coll = to_js_string(a.get("collection").unwrap_or(&Value::Null));
            let mut item = match a.get("item") {
                Some(Value::Object(o)) => o.clone(),
                _ => Map::new(),
            };
            match a.get("id") {
                Some(v) if !v.is_null() => item.insert("id".into(), v.clone()),
                _ => item.remove("id"),
            };
            let mut raw = Map::new();
            raw.insert(coll.clone(), json!([Value::Object(item)]));
            let probe = crate::geo_state::clean_geo(Some(&Value::Object(raw)), u, &|v, pre| match v {
                Some(x) if truthy(Some(x)) => to_js_string(x),
                _ => format!("{pre}0"),
            });
            let rec = probe.as_ref().and_then(|g| g.get(coll.as_str())).and_then(|l| l.as_array()).and_then(|l| l.first()).cloned();
            let Some(rec) = rec else {
                return Err(err(
                    "invalid_argument",
                    &format!("That is not a valid {coll} item."),
                    &["Check the fields against geo_list or the tool description."],
                ));
            };
            let given = a.get("id").filter(|v| truthy(Some(v))).cloned();
            let new_id = std::cell::RefCell::new(a.get("id").cloned().unwrap_or(Value::Null));
            p.change("Assistant: save a geo item", &mut |st: &mut Value| {
                if !truthy(st.get("geo")) {
                    st["geo"] = json!({});
                }
                if !truthy(st["geo"].get(coll.as_str())) {
                    st["geo"][coll.as_str()] = json!([]);
                }
                let list: Vec<Value> = arr(st["geo"].get(coll.as_str())).to_vec();
                let exists = given.as_ref().is_some_and(|g| list.iter().any(|x| x.get("id") == Some(g)));
                if exists {
                    let g = given.clone().unwrap_or(Value::Null);
                    let mapped: Vec<Value> = list
                        .iter()
                        .map(|x| {
                            if x.get("id") == Some(&g) {
                                let mut r = rec.clone();
                                r["id"] = g.clone();
                                r
                            } else {
                                x.clone()
                            }
                        })
                        .collect();
                    st["geo"][coll.as_str()] = Value::Array(mapped);
                } else {
                    let seq = st.get("seq").map_or(f64::NAN, crate::js::to_number);
                    st["seq"] = jnum(seq + 1.0);
                    let id = format!("g{}", crate::js::num_to_string(seq));
                    *new_id.borrow_mut() = json!(id);
                    let mut r = rec.clone();
                    r["id"] = json!(id);
                    if let Some(l) = st["geo"][coll.as_str()].as_array_mut() {
                        l.push(r);
                    }
                }
            });
            let id = new_id.borrow().clone();
            Ok(json!({ "collection": coll, "id": id }))
        }
        "collector_read" => Err(missing("collector_read (it is in cc-io-civil)")),
        "rail_line" => Err(missing("rail_line (the project's railChecks and railClearance)")),
        "soil_profile" => {
            let sec = find(&geo, "sections", a.get("section"), "section")?;
            let step = a.get("step").and_then(Value::as_f64).filter(|s| *s != 0.0 && !s.is_nan());
            let r = run_profile(&geo, sec.get("id").unwrap_or(&Value::Null), u, step).unwrap_or(Value::Null);
            let prof = r.get("profile").cloned().unwrap_or(Value::Null);
            let kk = |v: Option<&Value>| r3f(nf(v) * k);
            let borings: Vec<Value> = arr(prof.get("borings"))
                .iter()
                .map(|b| json!({ "name": b.get("name"), "station": kk(b.get("sta")), "offset": kk(b.get("off")) }))
                .collect();
            let stations: Vec<Value> = arr(prof.get("stations"))
                .iter()
                .map(|s| {
                    let layers: Vec<Value> = arr(s.get("stack"))
                        .iter()
                        .map(|l| json!({ "unit": l.get("unit"), "soil": l.get("soil"), "top": kk(l.get("top")), "bottom": kk(l.get("bottom")) }))
                        .collect();
                    json!({ "station": kk(s.get("sta")), "layers": layers })
                })
                .collect();
            Ok(json!({ "note": AID, "units": { "length": u }, "length": kk(prof.get("length")), "borings": borings, "stations": stations,
                "problems": codes(prof.get("problems")) }))
        }
        "slope_stability" => {
            let s = find(&geo, "slopes", a.get("slope"), "slope")?;
            let circle = a.get("circle").filter(|v| truthy(Some(v)));
            let eg = p.eg();
            let ground = eg.surface.as_ref().map(|sf| move |x: f64, y: f64| sf.z_at(x, y));
            let r = match &ground {
                Some(g) => run_slope(&geo, &s, u, Some(g), circle, 60.0),
                None => run_slope(&geo, &s, u, None, circle, 60.0),
            };
            let Some(crit) = r.get("critical").filter(|v| truthy(Some(v))) else {
                return Err(err(
                    "failed",
                    &format!("No slip circle could be found: {}", codes(r.get("problems")).join(", ")),
                    &["Check the section has ground under it (surface_elevation).", "Check the slope item names a section with borings."],
                ));
            };
            let c = crit.get("circle").cloned().unwrap_or(Value::Null);
            let sc = |key: &str| if circle.is_some() { r3(c.get(key)) } else { r3f(nf(c.get(key)) * k) };
            Ok(json!({ "note": AID, "units": { "length": u }, "method": s.get("method"), "factorOfSafety": r3(r.get("fs")), "target": 1.5,
                "centre": { "station": sc("xc"), "elevation": sc("zc") }, "radius": sc("R"), "entry": r3f(nf(crit.get("xl")) * k),
                "exit": r3f(nf(crit.get("xr")) * k), "circlesTried": r.get("tried"), "findings": codes(r.get("problems")) }))
        }
        "settlement_run" => {
            let s = find(&geo, "settles", a.get("settle"), "settlement")?;
            let r = run_settlement(&geo, &s, u);
            let Some(rows) = r.get("rows").filter(|v| truthy(Some(v))) else {
                return Err(err(
                    "failed",
                    &codes(r.get("problems")).join(", "),
                    &["Save a boring first and point the settlement item at it."],
                ));
            };
            let time = match r.get("time") {
                Some(t) if truthy(Some(t)) => json!({ "t50": r3(t.get("t50")), "t90": r3(t.get("t90")), "drainagePath": r3(t.get("Hdr")) }),
                Some(t) => t.clone(),
                None => Value::Null,
            };
            let layers: Vec<Value> = arr(Some(rows))
                .iter()
                .map(|x| {
                    json!({ "depth": r3(x.get("depth")), "stressBefore": r3(x.get("sigma0")), "stressAdded": r3(x.get("dsigma")),
                    "settlement": r3(x.get("s")), "kind": x.get("kind") })
                })
                .collect();
            Ok(json!({ "note": AID, "units": { "settlement": "m", "time": "years" }, "consolidation": r3(r.get("consolidation")),
                "immediate": r3(r.get("immediate")), "total": r3(r.get("total")), "time": time, "layers": layers, "findings": codes(r.get("problems")) }))
        }
        "junction_run" => {
            let j = find(&geo, "junctions", a.get("junction"), "junction")?;
            let obstacles = a.get("obstacles").filter(|v| truthy(Some(v))).cloned().unwrap_or(json!([]));
            let r = run_junction(&j, u, &obstacles);
            let ix = r.get("intersection").cloned().unwrap_or(Value::Null);
            let corners = arr(ix.get("corners"));
            let corner_rows: Vec<Value> = corners
                .iter()
                .map(|c| match c.get("fillet") {
                    Some(f) if truthy(Some(f)) => {
                        json!({ "tangent": r3(f.get("tangent")), "arc": r3(f.get("length")), "radius": r3(f.get("radius")) })
                    }
                    Some(f) => f.clone(),
                    None => Value::Null,
                })
                .collect();
            let curb = if corners.is_empty() {
                Value::Null
            } else {
                match j.get("curb") {
                    Some(c) if truthy(Some(c)) => c.clone(),
                    _ => json!("simple"),
                }
            };
            let crossings: Vec<Value> = arr(r.get("crossings"))
                .iter()
                .map(|c| {
                    let (x, y) = xy_r3(c.get("centre"));
                    json!({ "leg": c.get("leg"), "x": x, "y": y, "bars": arr(c.get("bars")).len() })
                })
                .collect();
            let tri: Vec<Value> = arr(r.get("triangles"))
                .iter()
                .map(|t| json!({ "leg": t.get("leg"), "side": t.get("side"), "blockedBy": t.get("blocked") }))
                .collect();
            Ok(
                json!({ "note": AID, "units": { "length": u }, "pavementArea": r3(ix.get("area")), "curbReturnLength": r3(ix.get("curbLength")),
                "corners": corner_rows, "sightDistance": r3(r.get("isd")), "curb": curb, "crossings": crossings, "sightTriangles": tri,
                "findings": codes(r.get("problems")) }),
            )
        }
        "stripe_run" => {
            let item = if truthy(a.get("stripe")) {
                find(&geo, "stripes", a.get("stripe"), "striping item")?
            } else {
                let mut plan = json!({ "lanesLeft": 1, "lanesRight": 1, "laneWidth": if u == "m" { 3.6 } else { 12.0 }, "centre": "double", "edge": true });
                if let (Some(po), Some(src)) = (plan.as_object_mut(), a.get("plan").and_then(Value::as_object)) {
                    for (key, v) in src {
                        po.insert(key.clone(), v.clone());
                    }
                }
                json!({ "plan": plan, "signs": [] })
            };
            let al = match a.get("alignment") {
                Some(v) if truthy(Some(v)) => Some(v.clone()),
                _ => item.get("alignment").cloned(),
            };
            let line = line_of(p, a.get("polyline"), al.as_ref())?;
            let r = run_stripe(&item, &line, u);
            let q = r.get("stripe").and_then(|s| s.get("quantities")).cloned().unwrap_or(Value::Null);
            let mut by_kind = Map::new();
            if let Some(l) = q.get("length").and_then(Value::as_object) {
                for (key, v) in l {
                    by_kind.insert(key.clone(), r3(Some(v)));
                }
            }
            let signs = r.get("signs").cloned().unwrap_or(Value::Null);
            let rows: Vec<Value> = arr(signs.get("signs"))
                .iter()
                .map(|s| json!({ "kind": s.get("kind"), "code": s.get("code"), "station": r3(s.get("station")), "side": s.get("side"), "x": r3(s.get("x")), "y": r3(s.get("y")) }))
                .collect();
            Ok(
                json!({ "note": AID, "units": { "length": u }, "lengthByKind": by_kind, "totalLength": r3(q.get("total")), "paintedArea": r3(q.get("paintedArea")),
                "signs": rows, "signCounts": signs.get("counts") }),
            )
        }
        "adjust_run" => {
            let net = if truthy(a.get("net")) {
                find(&geo, "nets", a.get("net"), "network")?
            } else {
                json!({ "points": a.get("points"), "obs": a.get("obs") })
            };
            if !truthy(net.get("points")) || !truthy(net.get("obs")) {
                return Err(err("invalid_argument", "Give a saved network or points and observations.", &["Pass net, or points and obs."]));
            }
            let pts: Vec<(String, Value)> = net
                .get("points")
                .and_then(Value::as_object)
                .map(|m| m.iter().map(|(id, v)| (id.clone(), v.clone())).collect())
                .unwrap_or_default();
            let free = net.get("free").and_then(Value::as_str) == Some("yes");
            let r = run_net(&pts, free, arr(net.get("obs")), crate::adjust::AdjustOpts::default());
            let chi = match r.get("chi2") {
                Some(c) if truthy(Some(c)) => {
                    json!({ "value": r3(c.get("value")), "low": r3(c.get("lo")), "high": r3(c.get("hi")), "pass": c.get("pass") })
                }
                Some(c) => c.clone(),
                None => Value::Null,
            };
            let mut points = Map::new();
            if let Some(m) = r.get("points").and_then(Value::as_object) {
                for (id, q) in m {
                    if truthy(q.get("fixed")) {
                        continue;
                    }
                    let ell = match r.get("ellipses").and_then(|e| e.get(id)) {
                        Some(e) if truthy(Some(e)) => {
                            json!({ "semiMajor": r3(e.get("semiMajor")), "semiMinor": r3(e.get("semiMinor")), "azimuthRadians": r3(e.get("azimuth")) })
                        }
                        Some(e) => e.clone(),
                        None => Value::Null,
                    };
                    points.insert(id.clone(), json!({ "x": r3(q.get("x")), "y": r3(q.get("y")), "ellipse": ell }));
                }
            }
            let obs: Vec<Value> = arr(r.get("obs"))
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let residual = match o.get("v") {
                        Some(Value::Array(v)) => Value::Array(v.iter().map(|x| r3(Some(x))).collect()),
                        v => r3(v),
                    };
                    json!({ "index": i, "type": o.get("type"), "residual": residual, "standardised": r3(o.get("w")), "flagged": truthy(o.get("flag")) })
                })
                .collect();
            Ok(json!({ "note": AID, "converged": r.get("converged"), "iterations": r.get("iterations"), "degreesOfFreedom": r.get("dof"),
                "sigma0": r3(r.get("sigma0")), "chiSquare": chi, "points": points, "observations": obs, "findings": codes(r.get("problems")) }))
        }
        "pit_run" => {
            let it = find(&geo, "pits", a.get("pit"), "pit")?;
            let r = run_pit(&it, u).map_err(|m| ToolErr { code: None, message: m, next: Vec::new(), retry: "never" })?;
            let model = r.get("model").cloned().unwrap_or(Value::Null);
            let res = r.get("result").cloned().unwrap_or(Value::Null);
            let sm = r.get("summary").cloned().unwrap_or(Value::Null);
            let blocks = nf(model.get("nx")) * nf(model.get("ny")) * nf(model.get("nz"));
            let benches: Vec<Value> = arr(sm.get("benches"))
                .iter()
                .map(|b| json!({ "level": b.get("level"), "ore": r3(b.get("ore")), "waste": r3(b.get("waste")), "grade": r3(b.get("grade")) }))
                .collect();
            let gt: Vec<Value> = arr(r.get("gradeTonnage"))
                .iter()
                .map(|g| json!({ "cutoff": r3(g.get("cutoff")), "tonnes": r3(g.get("tonnes")), "grade": r3(g.get("grade")) }))
                .collect();
            let ramp = r.get("ramp").cloned().unwrap_or(Value::Null);
            let road = match r.get("road") {
                Some(rd) if truthy(Some(rd)) && !arr(rd.get("pts")).is_empty() => {
                    json!({ "note": "a sketch on the stepped block walls, meters; not a haul-road design",
                    "lengthM": r3(rd.get("length")), "dropM": r3(rd.get("drop")), "benches": arr(rd.get("benches")).len(), "flags": rd.get("flags"),
                    "wallAngleDeg": r3(r.get("slopeUsed")) })
                }
                _ => Value::Null,
            };
            let phases = match r.get("phases") {
                Some(Value::Array(ph)) => Value::Array(
                    ph.iter()
                        .map(|q| {
                            json!({ "revenueFactor": r3(q.get("factor")), "blocks": q.get("result").and_then(|x| x.get("blocks")),
                            "value": r3(q.get("result").and_then(|x| x.get("value"))) })
                        })
                        .collect(),
                ),
                Some(v) => v.clone(),
                None => Value::Null,
            };
            let plan = match r.get("plan") {
                Some(pl) if truthy(Some(pl)) => {
                    json!({ "npv": r3(pl.get("npv")), "undiscountedCash": r3(pl.get("undiscounted")), "blocksLeftOut": pl.get("unscheduled"),
                    "periods": arr(pl.get("periods")).iter().map(|q| json!({ "period": q.get("period"), "ore": r3(q.get("ore")), "waste": r3(q.get("waste")),
                        "grade": r3(q.get("grade")), "cash": r3(q.get("cash")), "presentValue": r3(q.get("pv")) })).collect::<Vec<_>>() })
                }
                Some(pl) => pl.clone(),
                None => Value::Null,
            };
            Ok(
                json!({ "note": AID, "blocks": jnum(blocks), "minedBlocks": res.get("blocks"), "value": r3(res.get("value")), "oreTonnes": r3(res.get("ore")),
                "wasteTonnes": r3(res.get("waste")), "stripRatio": r3(sm.get("strip")), "benches": benches, "gradeTonnage": gt,
                "rampLength": { "perBench": r3(ramp.get("perBench")), "total": r3(ramp.get("total")) }, "haulRamp": road, "phases": phases, "schedule": plan }),
            )
        }
        "link_run" => {
            let l = find(&geo, "links", a.get("link"), "link")?;
            let eg = p.eg();
            let r = run_link(&l, u, eg.surface.as_ref());
            let los = r.get("los").cloned().unwrap_or(Value::Null);
            let bud = r.get("budget").cloned().unwrap_or(Value::Null);
            let av = r.get("availability").cloned().unwrap_or(Value::Null);
            let micro = |key: &str| match r3f(nf(av.get(key)) * 1e6) {
                Value::Number(n) => jnum(n.as_f64().unwrap_or(f64::NAN) / 1e6),
                other => other,
            };
            let tightest = match los.get("min") {
                Some(m) if truthy(Some(m)) => {
                    json!({ "atKm": r3(m.get("d")), "clearance": r3(m.get("clearance")), "fresnelRadius": r3(m.get("F1")),
                    "clearanceOverFresnel": r3(m.get("ratio")) })
                }
                Some(m) => m.clone(),
                None => Value::Null,
            };
            let tower = match r.get("tower") {
                Some(t) if truthy(Some(t)) => {
                    json!({ "shearKN": r3f(nf(t.get("shear")) / 1000.0), "momentKNm": r3f(nf(t.get("moment")) / 1000.0),
                    "overturnFactor": r3(t.get("fsOverturn")) })
                }
                Some(t) => t.clone(),
                None => Value::Null,
            };
            let nul = |v: Option<&Value>| if v.is_none_or(Value::is_null) { Value::Null } else { r3(v) };
            let legs = match r.get("legs") {
                Some(g) if truthy(Some(g)) => {
                    json!({ "note": "statics only; your tower code decides", "compressionKN": r3(g.get("compression")),
                    "upliftKN": r3(g.get("tension")), "useOfCapacity": nul(g.get("utilization")), "eulerLoadKN": nul(g.get("pcr")),
                    "bucklingUse": nul(g.get("bucklingUtil")) })
                }
                Some(g) => g.clone(),
                None => Value::Null,
            };
            Ok(json!({ "note": AID, "distanceKm": r3(r.get("dKm")), "freeSpaceLossDb": r3(r.get("fspl")), "receivedDbm": r3(bud.get("pr")),
                "fadeMarginDb": r3(bud.get("margin")), "lineOfSightClear": los.get("clear"), "tightest": tightest, "mastHeightAtA": r3(r.get("mast")),
                "availability": { "annualUnavailability": micro("annual"), "worstMonth": micro("worstMonth"),
                    "minutesPerYear": r3f(nf(av.get("secondsPerYear")) / 60.0), "method": "Vigants-Barnett multipath, no rain" },
                "tower": tower, "towerLegs": legs, "findings": codes(r.get("problems")) }))
        }
        "coverage_run" => {
            let c = find(&geo, "covers", a.get("cover"), "coverage")?;
            let eg = p.eg();
            let r = run_cover(&c, u, eg.surface.as_ref());
            if !truthy(r.get("ok")) {
                let cells =
                    arr(r.get("problems")).first().and_then(|q| q.get("cells")).map_or_else(|| "undefined".to_string(), to_js_string);
                return Err(err(
                    "failed",
                    &format!("Too many cells for that radius and cell size ({cells})."),
                    &["Use a larger cell size."],
                ));
            }
            let (nx, ny) = (nf(r.get("nx")), nf(r.get("ny")));
            let stride = (nx / 40.0).ceil().max(1.0);
            let sens = nf(c.get("sensitivity"));
            let pr = arr(r.get("pr"));
            let mut rows: Vec<Value> = Vec::new();
            let mut j = 0.0;
            while j < ny {
                let mut row: Vec<Value> = Vec::new();
                let mut i = 0.0;
                while i < nx {
                    let idx = i + nx * j;
                    let v = if idx >= 0.0 && idx < 1e15 { pr.get(idx as usize) } else { None };
                    let x = nf(v);
                    row.push(if x >= sens { r3f(x) } else { Value::Null });
                    i += stride;
                }
                rows.push(Value::Array(row));
                j += stride;
            }
            Ok(
                json!({ "note": AID, "units": { "length": u }, "coveredShare": r3(r.get("covered")), "farthestCovered": r3(r.get("farthest")),
                "cellsOverKnownGround": r.get("cells"), "cellSize": c.get("step"), "mapStride": jnum(stride), "mapDbm": rows,
                "findings": codes(r.get("problems")) }),
            )
        }
        "turnout_run" => {
            let t = find(&geo, "turnouts", a.get("turnout"), "turnout")?;
            let r = run_turnout(&t);
            if !truthy(r.get("ok")) {
                let ps = match r.get("problems") {
                    Some(v) if truthy(Some(v)) => Some(v),
                    _ => r.get("turnout").and_then(|x| x.get("problems")),
                };
                return Err(err(
                    "failed",
                    &format!("That turnout does not close: {}", codes(ps).join(", ")),
                    &["Check the switch length and switch angle."],
                ));
            }
            let tu = match r.get("turnout") {
                Some(x) if truthy(Some(x)) => x.clone(),
                _ => r.clone(),
            };
            let cl = arr(tu.get("centre"));
            let centre: Vec<Value> = cl
                .iter()
                .enumerate()
                .filter(|(i, _)| i % 4 == 0 || *i + 1 == cl.len())
                .map(|(_, q)| json!({ "x": r3(q.get("x")), "y": r3(q.get("y")) }))
                .collect();
            Ok(json!({ "note": AID, "frogNumber": tu.get("n"), "frogAngleDegrees": r3f(nf(tu.get("theta")) * 180.0 / std::f64::consts::PI),
                "radius": r3(tu.get("R")), "leadLength": r3(tu.get("lead")), "divergingSpeedKmh": if r.get("speed").is_none() { Value::Null } else { r3(r.get("speed")) },
                "straightBetween": if r.get("straight").is_none() { Value::Null } else { r3(r.get("straight")) }, "totalLength": r3(r.get("length")),
                "centreline": centre }))
        }
        "clearance_run" => {
            let c = find(&geo, "clearances", a.get("clearance"), "clearance")?;
            let r = run_clearance(&c);
            let al = r.get("allowance").cloned().unwrap_or(Value::Null);
            let poly: Vec<Value> = arr(r.get("polygon")).iter().map(|q| json!({ "o": r3(q.get("o")), "z": r3(q.get("z")) })).collect();
            Ok(
                json!({ "note": AID, "units": { "length": "m" }, "outlineWidth": r3(r.get("width")), "insideAllowance": r3(al.get("inside")),
                "outsideAllowance": r3(al.get("outside")), "leastTrackSpacing": r3(r.get("spacing")), "polygon": poly }),
            )
        }
        "traverse_run" => {
            let tv = find(&geo, "traverses", a.get("traverse"), "traverse")?;
            let start = (nf(tv.get("start").and_then(|s| s.get("x"))), nf(tv.get("start").and_then(|s| s.get("y"))));
            let legs: Vec<crate::adjust::Leg> = arr(tv.get("legs"))
                .iter()
                .map(|l| crate::adjust::Leg { dist: nf(l.get("dist")), az: nf(l.get("az")) * (std::f64::consts::PI / 180.0) })
                .collect();
            let end = tv.get("end").filter(|e| truthy(Some(e))).map(|e| (nf(e.get("x")), nf(e.get("y"))));
            let r = crate::adjust::bowditch(start, &legs, end);
            let problems: Vec<String> =
                if r.precision < 5000.0 { vec![format!("geo.traverse.loose {}", to_js_string(&r3f(r.precision)))] } else { Vec::new() };
            let precision = if r.precision == f64::INFINITY {
                "closed exactly".to_string()
            } else {
                format!("1 : {}", to_js_string(&jnum(round(r.precision))))
            };
            Ok(
                json!({ "note": AID, "units": { "length": u }, "misclosure": { "dx": r3f(r.misclosure.0), "dy": r3f(r.misclosure.1), "length": r3f(r.misclosure.2) },
                "perimeter": r3f(r.perimeter), "precision": precision,
                "points": r.points.iter().map(|q| json!({ "x": r3f(q.0), "y": r3f(q.1) })).collect::<Vec<_>>(), "findings": problems }),
            )
        }
        "geo_drawing" => {
            let seg = if u == "m" { 5.0 } else { 15.0 };
            let als: Vec<Value> = arr(p.state.get("alignments")).to_vec();
            let mut lines: Vec<(String, Vec<P>)> = Vec::new();
            for al in &als {
                let pl = p.alignment(al).polyline(seg, std::f64::consts::PI / 360.0).into_iter().map(|(x, y, _)| P { x, y }).collect();
                lines.push((crate::js::string_of(al.get("id")), pl));
            }
            // the first alignment with the id, as `find` does
            let lookup = |id: &str| lines.iter().find(|(i, _)| i == id).map(|(_, l)| l.clone());
            let d = run_drawing(&geo, u, &lookup);
            let ents = arr(d.get("entities"));
            let mut layers = Map::new();
            let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for e in ents {
                let l = to_js_string(e.get("layer").unwrap_or(&Value::Null));
                let c = layers.get(&l).and_then(Value::as_i64).unwrap_or(0);
                layers.insert(l, json!(c.saturating_add(1)));
                let own = [e.clone()];
                let qs: &[Value] = match e.get("pts") {
                    Some(v) if truthy(Some(v)) => arr(Some(v)),
                    _ => &own,
                };
                for q in qs {
                    let (x, y) = (nf(q.get("x")), nf(q.get("y")));
                    if x.is_finite() {
                        x0 = x0.min(x);
                        x1 = x1.max(x);
                        y0 = if y.is_nan() { y0 } else { y0.min(y) };
                        y1 = if y.is_nan() { y1 } else { y1.max(y) };
                    }
                }
            }
            let notes: Vec<String> = arr(d.get("notes"))
                .iter()
                .map(|n| format!("{} {}", to_js_string(n.get("code").unwrap_or(&Value::Null)), crate::js::string_of(n.get("item"))))
                .collect();
            Ok(json!({ "note": AID, "units": { "length": u }, "objects": ents.len(), "layers": layers,
                "extent": if ents.is_empty() { Value::Null } else { json!({ "x0": r3f(x0), "y0": r3f(y0), "x1": r3f(x1), "y1": r3f(y1) }) },
                "notDrawn": notes }))
        }
        other => Err(ToolErr { code: None, message: format!("No tool {other}."), next: Vec::new(), retry: "never" }),
    }
}
