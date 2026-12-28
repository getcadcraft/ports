//! drawing-units.js (0.17.0) against the JS: `node tests/drawing_units_oracle.mjs <partcraft-0.17.0>/app > tests/data/drawing_units_oracle.json`;
//! every case is replayed (floats to 1e-9, texts exactly).

mod common;

use cc_part::drawing_units as d;
use cc_part::jv;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawing_units_oracle.json");

fn und(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undefined") && !x.is_null())
}
fn units(v: Option<&Value>) -> Option<d::Units> {
    d::read_units(und(v))
}
fn opt(u: Option<d::Units>) -> Value {
    u.map_or(Value::Null, |u| u.to_json())
}
fn words(v: Vec<String>) -> Value {
    json!(v)
}

#[test]
fn drawing_units_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let u = || units(g.get("u"));
        let u1 = u();
        let dec = |o: &Value| o.get("dec").and_then(Value::as_u64).map(|x| x as u32);
        let got: Result<Value, String> = match op {
            "readOwnUnit" => Ok(d::read_own_unit(und(g.get("v")).or_else(|| g.get("v").filter(|x| x.is_null())))
                .map_or(Value::Null, |o| json!({"name": o.name, "mark": o.mark, "mm": jv::num(o.mm)}))),
            "readUnits" => {
                let v = if g["v"].as_str() == Some("$undefined") { None } else { g.get("v") };
                Ok(opt(d::read_units_with(v, g.get("metric").is_some())))
            }
            "isInch" => Ok(Value::Bool(d::is_inch(u1.as_ref()))),
            "perOf" => Ok(jv::num(d::per_of(u1.as_ref()))),
            "isMetricPick" => Ok(Value::Bool(d::is_metric_pick(u1.as_ref()))),
            "markFor" => Ok(Value::String(d::mark_for(u1.as_ref()))),
            "choiceOf" => Ok(Value::String(d::choice_of(u1.as_ref()).to_string())),
            "plain" => Ok(opt(d::plain(u1.as_ref()))),
            "unitsFor" => {
                let choice = jv::s(g, "choice");
                let step = g["step"].as_u64().unwrap_or(16) as u32;
                let o = und(g.get("own"));
                Ok(d::units_for_own(choice, step, jv::is_true(g.get("dual")), o).to_json())
            }
            "consts" => Ok(
                json!({"CHOICES": d::CHOICES, "MEASURE_CHOICES": d::MEASURE_CHOICES, "PICK_MM": d::PICK_MM.iter().map(|(k, v)| ((*k).to_string(), jv::num(*v))).collect::<serde_json::Map<String, Value>>(), "OWN_MM": d::OWN_MM, "FRACTION_STEPS": d::STEPS}),
            ),
            "drawingUsesUnits" => Ok(Value::Bool(d::drawing_uses_units(und(g.get("d"))))),
            "drawingUsesMetric" => Ok(Value::Bool(d::drawing_uses_metric(und(g.get("d"))))),
            "drawingUsesFeetOwn" => Ok(Value::Bool(d::drawing_uses_feet_own(und(g.get("d"))))),
            "unitsOfDim" => {
                let r = if g.get("none").is_some() { d::units_of_dim(None, None) } else { d::units_of_dim(g.get("drawing"), g.get("m")) };
                Ok(json!({"units": opt(r.units), "mark": r.mark}))
            }
            "figure" => {
                let o = &g["opts"];
                let opts = d::FigureOpts {
                    dec: if o.is_object() { dec(o) } else { None },
                    sym: if o.is_object() { o.get("sym").and_then(Value::as_str).unwrap_or("") } else { "" },
                    mark: jv::is_true(o.get("mark")),
                    exact: jv::is_true(o.get("exact")),
                };
                Ok(Value::String(d::figure(jv::n(g, "mm"), u1.as_ref(), opts)))
            }
            "noLeadZero" => Ok(Value::String(d::no_lead_zero(jv::s(g, "text")))),
            "dimRules" => {
                let lang = if g["lang"].as_str() == Some("$undefined") { "en" } else { jv::s(g, "lang") };
                let r = d::dim_rules(und(g.get("d")), lang);
                Ok(json!({"level": r.level, "comma": r.comma, "trim": r.trim, "asme": r.asme}))
            }
            "commaLang" => Ok(Value::Bool(d::comma_lang(jv::s(g, "code")))),
            "styleFigure" => {
                let r = und(g.get("rules")).map(|r| d::Rules {
                    level: jv::is_true(r.get("level")),
                    comma: jv::is_true(r.get("comma")),
                    trim: jv::is_true(r.get("trim")),
                    asme: jv::is_true(r.get("asme")),
                });
                let text = if g.get("num").is_some() { "5" } else { jv::s(g, "text") };
                Ok(Value::String(d::style_figure(text, r.as_ref(), jv::is_true(g.get("inch")))))
            }
            "tolWords" => {
                let (a, b) = d::tol_words(jv::n(g, "mm"), u1.as_ref(), jv::is_true(g.get("signed")));
                Ok(json!([a, b]))
            }
            "limitWords" => Ok(words(d::limit_words(jv::n(g, "hi"), jv::n(g, "lo"), u1.as_ref(), jv::s(g, "sym")))),
            "roundedFrom" => Ok(d::rounded_from(jv::n(g, "mm"), u1.as_ref()).map_or(Value::Null, |(i, m)| json!({"inch": i, "mm": m}))),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
