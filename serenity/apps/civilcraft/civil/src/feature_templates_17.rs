//! feature-templates.js (0.17.0, s-3311): what 0.17 added to the record of a feature template — `line` may be an alignment, an
//! offset alignment or a curve return, `noEnd`, `every`, `keys` and `ctl` (point controls by station, `cleanRanges`) — and the
//! `just` distance the rig keeps beside a point control. The 0.16 cleaner is [`crate::feature_templates::clean_feature_template`];
//! [`clean_feature_template_17`] is the 0.17 one (the same words, the new keys). The Project methods `installFeatureTemplates`
//! adds on top of them (`refPoints`, the rig with `ranges`) stand on `lineAsFeature` / `lineRef`, which are not in the tree.

use crate::i18n::t;
use crate::js::{self, number};
use serde_json::{Map, Value, json};

pub const MAX_KEYS: usize = 200;
pub const MAX_RANGES: usize = 40;
const SIDES: [&str; 3] = ["both", "L", "R"];

/// `num(v, lo, hi)` for a value that must already be a number.
fn num(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    let x = v.and_then(Value::as_f64).filter(|x| x.is_finite())?;
    (x >= lo && x <= hi).then_some(x)
}
/// `/^(p1|p2|…)\d{1,16}$/.test(String(v))` for the prefixes given (longest first where one is a prefix of another).
fn ref_id(v: Option<&Value>, prefixes: &[&str]) -> bool {
    let s = match v {
        None => "undefined".to_string(),
        Some(x) => js::to_js_string(x),
    };
    prefixes.iter().any(|p| s.strip_prefix(p).is_some_and(|d| (1..=16).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit())))
}
/// `just(units)`: how far just outside a point control a station is put (past the tolerance that merges two stations).
pub fn just(units: &str) -> f64 {
    if units == "m" { 0.02 } else { 0.05 }
}

/// `cleanRanges(list)`: the point controls of a feature template, cleaned (at most [`MAX_RANGES`]).
pub fn clean_ranges(list: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let src_list: Vec<&Value> = match list {
        Some(Value::Array(a)) => a.iter().take(MAX_RANGES * 2).collect(),
        _ => Vec::new(),
    };
    for r in src_list {
        if !r.is_object() {
            continue;
        }
        let code_s = r.get("code").map_or_else(|| "undefined".to_string(), js::to_js_string);
        let cb = code_s.as_bytes();
        let code_ok = !cb.is_empty()
            && cb.len() <= 16
            && cb[0].is_ascii_uppercase()
            && cb[1..].iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_');
        let (Some(from), Some(to)) = (num(r.get("from"), -1e9, 1e9), num(r.get("to"), -1e9, 1e9)) else { continue };
        if !code_ok || r["to"].as_f64().unwrap_or(f64::NAN) < r["from"].as_f64().unwrap_or(f64::NAN) {
            continue;
        }
        let src = ref_id(r.get("src"), &["oa", "rt", "a", "f"]).then(|| js::string_of(r.get("src")));
        let off = num(r.get("off"), 0.0, 1e5);
        let off2 = num(r.get("off2"), 0.0, 1e5);
        if src.is_none() && off.is_none() {
            continue;
        }
        let mut m = Map::new();
        m.insert("code".into(), r["code"].clone());
        m.insert("from".into(), json!(from));
        m.insert("to".into(), json!(to));
        match src {
            Some(s) => {
                m.insert("src".into(), json!(s));
                if r.get("z") == Some(&Value::Bool(true)) {
                    m.insert("z".into(), json!(true));
                }
            }
            None => {
                m.insert("off".into(), json!(off));
                if let Some(o2) = off2 {
                    m.insert("off2".into(), json!(o2));
                }
            }
        }
        out.push(Value::Object(m));
        if out.len() >= MAX_RANGES {
            break;
        }
    }
    out
}

/// `cleanFeatureTemplate(o, draft)` of 0.17: a record or `None` (untrusted: the project file). A `draft` may have no template yet.
pub fn clean_feature_template_17(o: Option<&Value>, draft: bool) -> Option<Value> {
    let o = o.filter(|v| v.is_object())?;
    let no_tpl = draft && matches!(o.get("tpl"), None | Some(Value::Null)) || draft && o.get("tpl") == Some(&json!(""));
    let tpl_ok = match o.get("tpl") {
        Some(Value::String(s)) => !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        _ => false,
    };
    if !ref_id(o.get("line"), &["oa", "rt", "a", "f"]) || (!no_tpl && !tpl_ok) {
        return None;
    }
    let mut out = Map::new();
    out.insert("id".into(), if ref_id(o.get("id"), &["ft"]) { json!(js::string_of(o.get("id"))) } else { Value::Null });
    let raw = match o.get("name") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    };
    let c: String = raw.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let name = js::slice16(js::trim(&c), 120);
    out.insert("name".into(), json!(if name.is_empty() { t("ft.name.default", &[]) } else { name }));
    out.insert("line".into(), json!(js::string_of(o.get("line"))));
    if !no_tpl {
        out.insert("tpl".into(), o["tpl"].clone());
    }
    let side = o.get("side").and_then(Value::as_str).filter(|s| SIDES.contains(s)).unwrap_or("both");
    out.insert("side".into(), json!(side));
    out.insert("on".into(), json!(o.get("on") != Some(&Value::Bool(false))));
    for (ks, lo, hi) in [(["from", "to"], -1e9, 1e9), (["cut", "fill"], 0.01, 100.0)] {
        for k in ks {
            let x = number(o.get(k));
            if x.is_finite() && x >= lo && x <= hi && !matches!(o.get(k), Some(Value::Null)) && o.get(k) != Some(&json!("")) {
                out.insert(k.into(), json!(x));
            }
        }
    }
    if o.get("noEnd") == Some(&Value::Bool(true)) {
        out.insert("noEnd".into(), json!(true));
    }
    if let Some(v) = num(o.get("every"), 0.01, 1e5) {
        out.insert("every".into(), json!(v));
    }
    let mut keys: Vec<f64> = Vec::new();
    if let Some(Value::Array(a)) = o.get("keys") {
        for v in a.iter().take(MAX_KEYS) {
            if let Some(x) = num(Some(v), -1e9, 1e9) {
                if !keys.contains(&x) {
                    keys.push(x);
                }
            }
        }
    }
    js::sort_by(&mut keys, |a, b| a - b);
    if !keys.is_empty() {
        out.insert("keys".into(), json!(keys));
    }
    let ctl = clean_ranges(o.get("ctl"));
    if !ctl.is_empty() {
        out.insert("ctl".into(), Value::Array(ctl));
    }
    Some(Value::Object(out))
}
