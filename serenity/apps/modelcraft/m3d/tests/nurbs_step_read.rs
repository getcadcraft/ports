//! JS-oracle test for `cc_m3d::nurbs_step_run::read_step` (readStep of nurbs/step.js, 0.17.0 under Node): STEP texts the g6 writer
//! makes (the cases of `nurbs_step_write_oracle.json`), files written the way other CAD programs write (boxes and cylinders as
//! planes, lines and circles; inch and metre units; voids; assemblies; sheets; B-spline curves and faces; a frustum; an extruded
//! outline; a plane with a hole) and hostile / damaged files. Expected values are the Node output, made with
//!   node oracle_read.mjs tests/data/nurbs_step_write_oracle.json > tests/data/nurbs_step_read_oracle.json
//! (the generator `gen.mjs` builds the entity text). Long arrays are summarised on both sides by `reduce` (count, sum, first, last).
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_step_run::{ReadOpts, ReadReport, read_step};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_step_read_oracle.json");
const WRITE: &str = include_str!("data/nurbs_step_write_oracle.json");

fn reduce(v: &Value) -> Value {
    match v {
        Value::Array(a) if a.len() > 16 => {
            let mut flat: Vec<f64> = Vec::new();
            fn walk(x: &Value, out: &mut Vec<f64>) {
                match x {
                    Value::Array(l) => l.iter().for_each(|y| walk(y, out)),
                    Value::Number(n) => out.push(n.as_f64().unwrap_or(f64::NAN)),
                    _ => {}
                }
            }
            walk(v, &mut flat);
            let s: f64 = flat.iter().sum();
            json!({ "n": a.len(), "flat": flat.len(), "sum": s, "first": reduce(&a[0]), "last": reduce(&a[a.len() - 1]) })
        }
        Value::Array(a) => Value::Array(a.iter().map(reduce).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), reduce(x))).collect()),
        _ => v.clone(),
    }
}

/// A JSON number that may be infinite (the oracle writes "Infinity" for it).
fn fin(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { json!("Infinity") }
}

/// What the Rust record keeps in another shape: a torus's `pc` of 0 is absent in the JS record, and an ssi curve's `sc` (its speed
/// scale, derived) is not written by the Rust `brep_to_json`. Both are dropped on both sides before comparing.
fn plain(v: &mut Value) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(plain),
        Value::Object(o) => {
            let kind = o.get("kind").and_then(|k| k.as_str()).map(|k| k.to_string());
            if kind.as_deref() == Some("ssi") {
                o.remove("sc");
            }
            if kind.as_deref() == Some("torus") && o.get("pc").and_then(|x| x.as_f64()) == Some(0.0) {
                o.remove("pc");
            }
            o.values_mut().for_each(plain);
        }
        _ => {}
    }
}

fn pair(p: &Option<(f64, f64)>) -> Value {
    match p {
        Some((v, a)) => json!({ "volume": fin(*v), "area": fin(*a) }),
        None => Value::Null,
    }
}

fn report_json(r: &ReadReport) -> Value {
    let mut checks = Map::new();
    for (id, c) in &r.checks {
        let mut o = Map::new();
        o.insert("ok".into(), json!(c.ok));
        o.insert("faces".into(), json!(c.faces));
        o.insert("shells".into(), json!(c.shells));
        o.insert("method".into(), c.method.map_or(Value::Null, |m| json!(m)));
        o.insert("exact".into(), pair(&c.exact));
        o.insert("mesh".into(), pair(&c.mesh));
        o.insert("tol".into(), pair(&c.tol));
        if let Some(w) = c.why {
            o.insert("why".into(), json!(w));
        }
        if let Some(f) = c.face {
            o.insert("face".into(), json!(f));
        }
        if let Some(c0) = &c.copy_of {
            o.insert("copyOf".into(), json!(c0));
        }
        checks.insert(id.clone(), Value::Object(o));
    }
    let solids = match &r.solids {
        Some(l) => Value::Object(l.iter().map(|(k, v)| (k.clone(), json!(v))).collect()),
        None => Value::Null,
    };
    let sag: Map<String, Value> =
        r.sag.iter().map(|(k, v)| (k.clone(), if v.is_finite() { json!(v) } else { json!("Infinity") })).collect();
    json!({
        "faces": { "file": r.faces_file, "read": r.faces_read },
        "solids": solids,
        "checks": checks,
        "dropped": r.dropped.iter().map(|d| json!({ "entity": d.entity, "name": d.name, "why": d.why, "faces": d.faces, "read": d.read })).collect::<Vec<_>>(),
        "placed": r.placed,
        "unplaced": r.unplaced,
        "sag": sag,
    })
}

#[test]
fn read_step_matches_js() {
    let want = parse(ORACLE);
    let write = parse(WRITE);
    let (mut ok, mut errs, mut lenient) = (0, 0, 0);
    let mut bad: Vec<String> = Vec::new();
    for c in list(&want["cases"]) {
        // (the oracle was reduced after the JS wrote its records: the same two normalisations are made on the expected side)
        let name = c["name"].as_str().unwrap_or("?").to_string();
        let text: String = match c["src"].as_str() {
            Some(src) => list(&write["cases"])
                .iter()
                .find(|w| w["name"].as_str() == Some(src))
                .and_then(|w| w["text"].as_str().map(|t| t.to_string()))
                .unwrap_or_default(),
            None => c["text"].as_str().unwrap_or("").to_string(),
        };
        assert!(!text.is_empty() || name.starts_with("hostile:empty"), "{name}: no text");
        let opts = ReadOpts { place: c["opts"]["place"].as_bool().unwrap_or(true), verify: c["opts"]["verify"].as_bool().unwrap_or(true) };
        let got = read_step(&text, &opts);
        if let Some(code) = c["err"].as_str() {
            match &got {
                Err(f) if !code.starts_with("JS:") => {
                    if f.code != code {
                        bad.push(format!("{name}: error {} want {code}", f.code));
                    }
                    errs += 1;
                }
                Err(_) => errs += 1,
                Ok(_) if code.starts_with("JS:") => lenient += 1,
                Ok(_) => bad.push(format!("{name}: Ok but JS failed with {code}")),
            }
            continue;
        }
        match got {
            Err(f) => bad.push(format!("{name}: Err {} but JS read it", f.code)),
            Ok((doc, rep)) => {
                let mut raw = json!({ "doc": cc_m3d::nurbs_doc::to_json(&doc), "report": report_json(&rep) });
                plain(&mut raw);
                let g = reduce(&raw);
                let mut d: Vec<String> = Vec::new();
                diff(&name, &g, &c["ok"], &mut d);
                if d.is_empty() {
                    ok += 1;
                } else {
                    bad.push(format!(
                        "{name}: {} differences, first: {}",
                        d.len(),
                        d.iter().take(4).cloned().collect::<Vec<_>>().join(" | ")
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of the cases differ ({ok} equal, {errs} refused alike, {lenient} lenient):\n{}", bad.len(), bad.join("\n"));
    assert!(ok >= 50, "{ok} equal");
}
