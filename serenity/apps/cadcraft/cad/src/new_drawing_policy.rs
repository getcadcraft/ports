//! new-drawing-policy.js (CadCraft 0.17.0, 0.10 DP.1): what a new drawing starts with once the person's Default Policies are asked.
//! With no add-on, or with nothing set, each function answers None / does nothing and a new drawing is what it always was.
//!
//! The defaults hook (`policy(name, ctx)` of defaults-hook.js) is handed in as a [`Policy`]: a function from a policy name and the
//! drawing's unit system to the value set (JSON), or None.
//!
//! [`policy_units`], [`system_of`], [`apply_new_drawing_policy`], [`policy_paper`].

use serde_json::Value;

use crate::doc::Doc;
use crate::entity::num;

/// `policy(name, ctx)`: the Default Policies hook; `ctx` = `{ system }` when given.
pub type Policy<'a> = &'a dyn Fn(&str, Option<&str>) -> Option<Value>;

fn ins(k: &str) -> Option<&'static str> {
    Some(match k {
        "none" => "",
        "mm" => "millimeters",
        "cm" => "centimeters",
        "m" => "meters",
        "in" => "inches",
        "ft" => "feet",
        "usft" => "ussurveyfeet",
        _ => return None,
    })
}
fn lunit(k: &str) -> Option<f64> {
    Some(match k {
        "scientific" => 1.0,
        "decimal" => 2.0,
        "engineering" => 3.0,
        "architectural" => 4.0,
        "fractional" => 5.0,
        _ => return None,
    })
}
fn imperial(u: &str) -> bool {
    matches!(u, "inches" | "feet" | "ussurveyfeet" | "yards" | "miles" | "microinches" | "mils")
}

/// `policyUnits()`: a new drawing's units ($INSUNITS name; "" = none); None = not set (policy cadcraft.units, else all.system:
/// metric → millimeters, imperial → inches).
pub fn policy_units(policy: Policy) -> Option<String> {
    if let Some(Value::String(u)) = policy("cadcraft.units", None)
        && let Some(r) = ins(&u)
    {
        return Some(r.to_string());
    }
    match policy("all.system", None) {
        Some(Value::String(s)) if s == "metric" => Some("millimeters".into()),
        Some(Value::String(s)) if s == "imperial" => Some("inches".into()),
        _ => None,
    }
}

/// `systemOf(units)`: the unit system of a drawing with those units (none: all.system, else metric).
pub fn system_of(units: &str, policy: Policy) -> &'static str {
    if imperial(units) {
        return "imperial";
    }
    if !units.is_empty() {
        return "metric";
    }
    if policy("all.system", None) == Some(Value::String("imperial".into())) { "imperial" } else { "metric" }
}

/// `applyNewDrawingPolicy(doc)`: on a NEW, empty drawing only: length format (`meta.lunits`), precision (`meta.luprec`) and the text
/// height new text gets (`current.textHeight`) → what was set (`format`, `precision`, `textHeight`).
pub fn apply_new_drawing_policy(doc: &mut Doc, policy: Policy) -> Vec<&'static str> {
    let mut set = Vec::new();
    let units = match doc.meta.get("units") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => crate::js::to_js_string(v),
    };
    let sys = system_of(&units, policy);
    if let Some(Value::String(f)) = policy("cadcraft.length.format", Some(sys))
        && let Some(n) = lunit(&f)
    {
        doc.meta.insert("lunits".into(), num(n));
        set.push("format");
    }
    if let Some(p) = policy("cadcraft.length.precision", Some(sys)).and_then(|v| v.as_f64())
        && p.is_finite()
        && p == p.trunc()
        && (0.0..=8.0).contains(&p)
    {
        doc.meta.insert("luprec".into(), num(p));
        set.push("precision");
    }
    if let Some(h) = policy("cadcraft.text.height", Some(sys)).and_then(|v| v.as_f64())
        && h > 0.0
        && h <= 100_000.0
    {
        doc.current.text_height = h;
        set.push("textHeight");
    }
    set
}

/// `policyPaper(units)`: the paper a new sheet gets (policy cadcraft.sheet.paper), a sheets.js paper key; None when not set.
pub fn policy_paper(units: &str, policy: Policy) -> Option<String> {
    match policy("cadcraft.sheet.paper", Some(system_of(units, policy))) {
        Some(Value::String(k)) if !k.is_empty() => Some(k),
        _ => None,
    }
}
