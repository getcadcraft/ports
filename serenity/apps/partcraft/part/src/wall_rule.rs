//! wall-rule.js — ORS4.29: the part's Wall rule: `part.wallRule { wall?, draft?, clearance?, ribShare? }` gives the starting values
//! of a new Shell, Draft, Lip and groove and Printed hardware, and marks the step `followWall`.

use crate::js;
use crate::jv;
use serde_json::{Map, Value};

pub const RULE_KEYS: [&str; 4] = ["wall", "draft", "clearance", "ribShare"];
/// `RULE_RANGE[key]`.
pub fn rule_range(k: &str) -> (f64, f64) {
    match k {
        "wall" => (1e-6, 1e5),
        "draft" => (0.0, 30.0),
        "clearance" => (0.0, 100.0),
        _ => (1e-6, 10.0),
    }
}
/// The step types that can follow the rule.
pub const FOLLOW_TYPES: [&str; 4] = ["shell", "draft", "lipgroove", "hardware"];
pub const DEFAULT_SHARE: f64 = 1.0;
const GAP_KINDS: [&str; 2] = ["hinge", "spline"];

fn good(k: &str, v: Option<&Value>) -> bool {
    let (lo, hi) = rule_range(k);
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}

/// `readWallRule(raw)`: only the numbers that are right are kept; `None` when none is.
pub fn read_wall_rule(raw: Option<&Value>) -> Option<Value> {
    let o = raw?.as_object()?;
    let mut out = Map::new();
    for k in RULE_KEYS {
        if good(k, o.get(k)) {
            out.insert(k.to_string(), o.get(k).cloned().unwrap_or(Value::Null));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// `ribShare(part)`.
pub fn rib_share(part: &Value) -> f64 {
    jv::as_num(part.get("wallRule").and_then(|r| r.get("ribShare"))).unwrap_or(DEFAULT_SHARE)
}

/// `ruleValues(part, f)`: the values the rule gives a step of this kind (`{}` when it has none).
pub fn rule_values(part: &Value, f: &Value) -> Vec<(String, f64)> {
    let r = part.get("wallRule");
    let rv = |k: &str| jv::as_num(r.and_then(|r| r.get(k)));
    let mut o: Vec<(String, f64)> = Vec::new();
    let ty = jv::s(f, "type");
    let kind = jv::s(f, "kind");
    if ty == "hardware" && kind == "standoff" && (rv("draft").is_some() || jv::as_num(f.get("ribDraft")).is_some_and(|d| d > 0.0)) {
        o.push(("ribDraft".into(), rv("draft").unwrap_or(0.0)));
    }
    if ty == "shell" && rv("wall").is_some() {
        o.push(("t".into(), rv("wall").unwrap_or(0.0)));
    } else if ty == "draft" && rv("draft").is_some() {
        let d = rv("draft").unwrap_or(0.0);
        o.push(("angle".into(), d));
        if f.get("angle2").is_some() {
            o.push(("angle2".into(), d));
        }
    } else if ty == "lipgroove" && rv("clearance").is_some() {
        o.push(("gap".into(), rv("clearance").unwrap_or(0.0)));
    } else if ty == "hardware" {
        if let Some(w) = rv("wall") {
            o.push(("wall".into(), w));
            if kind == "standoff" {
                o.push(("ribT".into(), js::str_num(&js::to_precision(w * rib_share(part), 12))));
            }
        }
        if let Some(c) = rv("clearance").filter(|_| GAP_KINDS.contains(&kind)) {
            o.push(("gap".into(), c));
        }
    }
    o
}

/// `startFromRule(part, f, given)`: give a new step the rule's starting values and the mark; true when it did.
pub fn start_from_rule(part: &Value, f: &mut Value, given: &Value) -> bool {
    if !FOLLOW_TYPES.contains(&jv::s(f, "type")) || !jv::truthy(part.get("wallRule")) {
        return false;
    }
    let v = rule_values(part, f);
    if v.is_empty() {
        return false;
    }
    for (k, x) in v {
        if given.get(&k).is_none() {
            jv::set(f, &k, jv::num(x));
        }
    }
    if given.get("followWall").is_none() {
        jv::set(f, "followWall", true.into());
    }
    true
}

/// `applyWallRule(part)`: the marked steps take the new numbers; the ids that changed.
pub fn apply_wall_rule(part: &mut Value) -> Vec<String> {
    let mut changed = Vec::new();
    let snapshot = part.clone();
    let Some(fs) = part.get_mut("features").and_then(Value::as_array_mut) else { return changed };
    for f in fs {
        if !jv::is_true(f.get("followWall")) || !FOLLOW_TYPES.contains(&jv::s(f, "type")) {
            continue;
        }
        let mut did = false;
        for (k, x) in rule_values(&snapshot, f) {
            if jv::as_num(f.get(&k)) != Some(x) {
                jv::set(f, &k, jv::num(x));
                did = true;
            }
        }
        if did {
            changed.push(jv::s(f, "id").to_string());
        }
    }
    changed
}

/// `setRuleValue(part, key, value)`: set (or, with null, clear) one number of the rule; `None` or an error key.
pub fn set_rule_value(part: &mut Value, key: &str, value: Option<&Value>) -> Option<String> {
    if !RULE_KEYS.contains(&key) {
        return Some("wallrule.err.key".into());
    }
    let mut r: Map<String, Value> = part.get("wallRule").and_then(Value::as_object).cloned().unwrap_or_default();
    let clear = match value {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.is_empty(),
        _ => false,
    };
    if clear {
        r.remove(key);
    } else if !good(key, value) {
        return Some(format!("wallrule.err.{key}"));
    } else {
        r.insert(key.to_string(), value.cloned().unwrap_or(Value::Null));
    }
    if r.is_empty() {
        jv::del(part, "wallRule");
    } else {
        jv::set(part, "wallRule", Value::Object(r));
    }
    None
}

/// `typed(s)`: a typed text as a number, or NaN. Plain decimals only.
pub fn typed(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_whitespace());
    let b = t.strip_prefix(['+', '-']).unwrap_or(t);
    let (int, frac) = match b.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (b, None),
    };
    let digits = |x: &str| x.bytes().all(|c| c.is_ascii_digit());
    let ok = match frac {
        None => !int.is_empty() && digits(int),
        Some(f) => (!int.is_empty() && digits(int) && digits(f)) || (int.is_empty() && !f.is_empty() && digits(f)),
    };
    if ok { js::str_num(t) } else { f64::NAN }
}

/// `followers(part)`: the steps that follow the rule.
pub fn followers(part: &Value) -> Vec<Value> {
    jv::arr(part.get("features"))
        .iter()
        .filter(|f| jv::is_true(f.get("followWall")) && FOLLOW_TYPES.contains(&jv::s(f, "type")))
        .cloned()
        .collect()
}
