//! solar-agent.js (0.17.0, 0.8 EG.15): assistant tools for ground PV arrays on terrain — `solar_list`, `solar_plan`, `solar_yield`, `solar_save`.
//! [`solar_tool_defs`] holds the definitions as `solarTools(app)` makes them (generated from the JavaScript, text unchanged) and [`run`] the runs on a
//! [`Project`]; the caller redraws after an edit (`app.changed`). Every refusal carries the JS's code, text and hints ([`ToolErr`]).

use serde_json::{Map, Value, json};

use crate::js::{arr, jnum, number, round, to_js_string, truthy};
pub use crate::massopt_agent::ToolErr;
use crate::massopt_agent::err;
use crate::project::Project;
use crate::solar::{clean_solar_array, defaults, summary_of, yield_ground};
use crate::solar_run::{ground_of, plan_array};

/// `solarTools(app)` without the runs: the four definitions in the order the JS gives them.
pub fn solar_tool_defs() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("solar_agent_tools.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

const AID: &str = "A calculation aid for early design, not a stamped design or a yield report: an engineer checks every result.";

fn r2(v: f64) -> Value {
    if v.is_finite() { jnum(round(v * 100.0) / 100.0) } else { Value::Null }
}

/// `say(n)`: the words of a note or error key, with its variables.
fn say(n: &Value) -> String {
    let key = match n.get("key") {
        Some(k) if truthy(Some(k)) => to_js_string(k),
        _ => to_js_string(n),
    };
    let words = match key.as_str() {
        "solar.err.module" => "The module numbers are not usable (power, size, voltage and current must be positive).".to_string(),
        "solar.err.noground" => "There is no ground surface yet: build the existing ground from points first.".to_string(),
        "solar.err.region" => "The region has fewer than three corners, or the parcel or pad id is unknown.".to_string(),
        "solar.err.nosite" => "Give latitude and longitude so the sun can be placed.".to_string(),
        "pv.err.polar" => "The sun does not rise at the winter solstice there: the no-shade row rule has no answer.".to_string(),
        "solar.err.noarray" => "No tables to work from.".to_string(),
        "solar.note.starter" => "The module numbers are generic starter values, not a maker datasheet.".to_string(),
        "solar.note.steep" => "Places were left empty: the ground is steeper than the slope limit.".to_string(),
        "solar.note.pile" => "Places were left empty: the piles would be taller than the limit.".to_string(),
        "solar.note.cap" => "Stopped at the table cap.".to_string(),
        _ => key,
    };
    match n.get("vars").and_then(Value::as_object) {
        Some(v) if truthy(n.get("vars")) => {
            let parts: Vec<String> = v.iter().map(|(k, x)| format!("{k} {}", to_js_string(x))).collect();
            format!("{words} ({})", parts.join(", "))
        }
        _ => words,
    }
}

fn merge(p: &Project, a: &Value) -> Result<Value, ToolErr> {
    let saved = if truthy(a.get("id")) {
        let found = arr(p.state.get("solar").and_then(|s| s.get("arrays"))).iter().find(|x| x.get("id") == a.get("id")).cloned();
        match found {
            Some(s) => Some(s),
            None => {
                return Err(err(
                    "not_found",
                    &format!("There is no solar array {}.", to_js_string(a.get("id").unwrap_or(&Value::Null))),
                    &["Call solar_list to see the saved arrays."],
                ));
            }
        }
    } else {
        None
    };
    let mut base = saved.unwrap_or_else(
        || json!({ "id": null, "name": "Solar array", "region": null, "keep": [], "ground": "auto", "site": null, "module": null, "options": {} }),
    );
    if truthy(a.get("name")) {
        base["name"] = a["name"].clone();
    }
    if truthy(a.get("region")) {
        base["region"] = a["region"].clone();
    }
    let fin = |k: &str| a.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
    if fin("latitude").is_some() || fin("longitude").is_some() {
        let mut site = match base.get("site") {
            Some(Value::Object(o)) => o.clone(),
            _ => Map::new(),
        };
        if let Some(l) = fin("latitude") {
            site.insert("lat".into(), jnum(l));
        }
        if let Some(l) = fin("longitude") {
            site.insert("lon".into(), jnum(l));
        }
        base["site"] = Value::Object(site);
    }
    if truthy(a.get("options")) {
        let mut o = match base.get("options") {
            Some(Value::Object(o)) => o.clone(),
            _ => Map::new(),
        };
        if let Some(n) = a.get("options").and_then(Value::as_object) {
            for (k, v) in n {
                o.insert(k.clone(), v.clone());
            }
        }
        base["options"] = Value::Object(o);
    }
    for k in ["module", "keep", "ground"] {
        if truthy(a.get(k)) {
            base[k] = a[k].clone();
        }
    }
    Ok(base)
}

fn build(p: &Project, a: &Value) -> Result<Value, ToolErr> {
    let mut raw = merge(p, a)?;
    if !truthy(raw.get("region")) {
        return Err(err(
            "invalid_argument",
            "No region: say a parcel, a pad or the corners.",
            &["Pass region: { kind: \"poly\", pts: [...] }, or a parcel or pad id from site_describe."],
        ));
    }
    if !truthy(raw.get("id")) {
        raw["id"] = json!("sa0");
    }
    clean_solar_array(Some(&raw), &|_v, pre| format!("{pre}0")).ok_or_else(|| {
        err("invalid_argument", "That region is not usable.", &["A polygon needs at least three corners with numeric x and y."])
    })
}

fn summary(p: &Project, plan: &Value) -> Value {
    if !truthy(plan.get("ok")) {
        return json!({ "error": say(plan.get("error").unwrap_or(&Value::Null)) });
    }
    let m = if p.state.get("units").and_then(Value::as_str) == Some("m") { 1.0 } else { 0.3048 };
    let pit = |k: &str| r2(number(plan.get("pitch").and_then(|x| x.get(k))) / m);
    let tables = arr(plan.get("tables"));
    let tallest = if tables.is_empty() {
        Value::Null
    } else {
        let mut mx = f64::NEG_INFINITY;
        for t in tables {
            let v = number(t.get("pileMax"));
            if v.is_nan() {
                mx = f64::NAN;
                break;
            }
            mx = mx.max(v);
        }
        r2(mx)
    };
    json!({ "tables": plan.get("count"), "modules": plan.get("modules"), "kWp": plan.get("kwp"),
        "rowPitch": { "min": pit("min"), "mean": pit("mean"), "max": pit("max"), "flat": r2(number(plan.get("flatPitch")) / m) },
        "tallestPile": tallest, "leftEmpty": plan.get("skipped"), "notes": arr(plan.get("notes")).iter().map(say).collect::<Vec<_>>() })
}

fn merged(a: Value, b: &Value) -> Value {
    let mut m = a;
    if let (Some(o), Some(s)) = (m.as_object_mut(), b.as_object()) {
        for (k, v) in s {
            o.insert(k.clone(), v.clone());
        }
    }
    m
}

const GIVE: &str = "Give latitude and longitude, a region and a ground surface.";

/// Run one tool of `solarTools(app)` on the project; `Err` is the JS `ToolErr` (code, message, next, retry).
pub fn run(name: &str, p: &mut Project, a: &Value) -> Result<Value, ToolErr> {
    match name {
        "solar_list" => {
            let list: Vec<Value> = arr(p.state.get("solar").and_then(|s| s.get("arrays")))
                .iter()
                .map(|x| {
                    let region = x.get("region").cloned().unwrap_or(Value::Null);
                    let reg = if region.get("kind").and_then(Value::as_str) == Some("poly") {
                        json!({ "kind": "poly", "corners": arr(region.get("pts")).len() })
                    } else {
                        region
                    };
                    json!({ "id": x.get("id"), "name": x.get("name"), "region": reg, "ground": x.get("ground"), "site": x.get("site"),
                        "modulePowerWp": x.get("module").and_then(|m| m.get("wp")), "options": x.get("options"),
                        "summary": x.get("summary").filter(|s| truthy(Some(s))).cloned().unwrap_or(Value::Null) })
                })
                .collect();
            Ok(json!({ "note": AID, "arrays": list }))
        }
        "solar_plan" => {
            let c = build(p, a)?;
            let plan = plan_array(p, &c);
            let d = defaults();
            let head =
                json!({ "note": AID, "defaults": { "tilt": d.get("tilt"), "setback": d.get("setback"), "maxSlope": d.get("maxSlope") } });
            Ok(merged(head, &summary(p, &plan)))
        }
        "solar_yield" => {
            let c = build(p, a)?;
            let plan = plan_array(p, &c);
            if !truthy(plan.get("ok")) {
                return Err(err("invalid_argument", &say(plan.get("error").unwrap_or(&Value::Null)), &[GIVE]));
            }
            if !truthy(plan.get("count")) {
                return Err(err(
                    "invalid_argument",
                    "No tables fit there, so there is no energy to work out.",
                    &["Widen the region, reduce the setback or raise maxSlope."],
                ));
            }
            let ground = ground_of(p, Some(&c));
            let y = match &ground {
                Some(s) => {
                    let f = |x: f64, y: f64| s.z_at(x, y).unwrap_or(f64::NAN);
                    yield_ground(&plan, &json!({ "ground": true }), Some(&f))
                }
                None => yield_ground(&plan, &json!({}), None),
            };
            if !truthy(y.get("ok")) {
                return Err(err("invalid_argument", &say(y.get("error").unwrap_or(&Value::Null)), &[]));
            }
            let t = y.get("res").and_then(|r| r.get("total")).cloned().unwrap_or(Value::Null);
            let horizon = match y.get("shade").and_then(|s| s.get("horizon")).and_then(|h| h.get("el")).and_then(Value::as_array) {
                Some(el) if !el.is_empty() => r2(el
                    .iter()
                    .map(|v| number(Some(v)))
                    .fold(f64::NEG_INFINITY, |m, v| if m.is_nan() || v.is_nan() { f64::NAN } else { m.max(v) })),
                _ => Value::Null,
            };
            let mut notes: Vec<Value> = arr(plan.get("notes")).iter().map(|n| json!(say(n))).collect();
            for n in arr(y.get("notes")) {
                notes.push(json!(match n.get("key") {
                    Some(k) if truthy(Some(k)) => to_js_string(k),
                    _ => to_js_string(n),
                }));
            }
            let shade_loss = match t.get("shadeLossPct") {
                Some(v) if !v.is_null() => number(Some(v)),
                _ => 0.0,
            };
            let head = json!({ "note": format!("{AID} The sky is a clear-sky model.") });
            let mut out = merged(head, &summary(p, &plan));
            let rest = json!({ "acKwh": jnum(round(number(t.get("acKwh")))), "specificKwhPerKwp": jnum(round(number(t.get("specificKwhKwp")))),
                "performanceRatio": r2(number(t.get("pr"))), "shadeLossPercent": r2(shade_loss), "highestHorizonDegrees": horizon, "notes": notes });
            out = merged(out, &rest);
            Ok(out)
        }
        "solar_save" => {
            let c = build(p, a)?;
            let plan = plan_array(p, &c);
            if !truthy(plan.get("ok")) {
                return Err(err("invalid_argument", &say(plan.get("error").unwrap_or(&Value::Null)), &[GIVE]));
            }
            let cid = to_js_string(c.get("id").unwrap_or(&Value::Null));
            let exists = arr(p.state.get("solar").and_then(|s| s.get("arrays"))).iter().any(|x| x.get("id") == c.get("id"));
            let id = if cid != "sa0" && exists { cid } else { p.next_id("sa") };
            let mut rec = c.clone();
            rec["id"] = json!(id);
            rec["summary"] = summary_of(Some(&*plan), None);
            let rec2 = rec.clone();
            let id2 = id.clone();
            p.change("Assistant: save a solar array", &mut |st: &mut Value| {
                if !truthy(st.get("solar")) {
                    st["solar"] = json!({ "arrays": [] });
                }
                if let Some(list) = st["solar"]["arrays"].as_array_mut() {
                    match list.iter().position(|x| x.get("id").and_then(Value::as_str) == Some(id2.as_str())) {
                        Some(i) => {
                            if let Some(slot) = list.get_mut(i) {
                                *slot = rec2.clone();
                            }
                        }
                        None => list.push(rec2.clone()),
                    }
                }
            });
            Ok(json!({ "array": id, "name": rec.get("name"), "tables": plan.get("count"), "kWp": plan.get("kwp") }))
        }
        other => Err(ToolErr { code: None, message: format!("No tool {other}."), next: Vec::new(), retry: "never" }),
    }
}
