//! sheet-rules.js — 0.17 ORS4.30: named sheet rules of your own (material, thickness, inside radius, K-factor or bend
//! table, relief). DOM-free; the whole module. The list is kept in the browser's store in the JS; here the store is the
//! [`RuleStorage`] trait (a `getItem`/`setItem` pair), so a host passes its own. Picking a rule on a part copies its
//! figures into the part, which therefore opens the same without the list.
//!
//! `rule = { name, material, t, r, k, table?, relief, reliefWidth }`; on a Base flange or Convert feature the tag
//! `rule: { name, material, relief, reliefWidth }` (what later flanges start with).

use crate::asm_slow::locale_compare;
use crate::js;
use crate::jv;
use serde_json::Value;

/// `STORE_KEY`.
pub const STORE_KEY: &str = "partcraft.sheetRules";
/// `MAX_RULES`.
pub const MAX_RULES: usize = 100;
/// `MAX_NAME`.
pub const MAX_NAME: usize = 60;
const RELIEF_KINDS: [&str; 3] = ["rect", "slit", "none"];

/// A key-value store holding one text under [`STORE_KEY`] (the browser's `localStorage`).
pub trait RuleStorage {
    /// `getItem(STORE_KEY)`.
    fn get_item(&self) -> Option<String>;
    /// `setItem(STORE_KEY, text)`; false when the store refuses (the JS throws and `keep` answers false).
    fn set_item(&mut self, text: &str) -> bool;
}

/// A store in memory (a full one is `fail`).
#[derive(Clone, Debug, Default)]
pub struct MemStorage {
    pub text: Option<String>,
    pub fail: bool,
}

impl RuleStorage for MemStorage {
    fn get_item(&self) -> Option<String> {
        self.text.clone()
    }
    fn set_item(&mut self, text: &str) -> bool {
        if self.fail {
            return false;
        }
        self.text = Some(text.to_string());
        true
    }
}

fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}

/// `words(v)`: a string without controls and `<>`, trimmed, runs of white space as one space, at most 60 units.
fn words(v: Option<&Value>) -> String {
    let Some(s) = jv::as_str(v) else { return String::new() };
    let kept: String = s.chars().filter(|&c| !(c <= '\u{1f}' || c == '\u{7f}' || c == '<' || c == '>')).collect();
    let mut out = String::new();
    let mut ws = false;
    for c in js::trim(&kept).chars() {
        if js::is_ws(c) {
            ws = true;
        } else {
            if ws {
                out.push(' ');
                ws = false;
            }
            out.push(c);
        }
    }
    js::slice16(&out, MAX_NAME)
}

/// `cleanRuleTag(o)`: the part of a rule a feature keeps: cleaned, or null.
pub fn clean_rule_tag(o: Option<&Value>) -> Option<Value> {
    let o = o.filter(|o| o.is_object())?;
    let name = words(o.get("name"));
    if name.is_empty() {
        return None;
    }
    let mut out = jv::obj(vec![("name", name.into()), ("material", words(o.get("material")).into())]);
    if let Some(rel) = jv::as_str(o.get("relief")) {
        if RELIEF_KINDS.contains(&rel) && num(o.get("reliefWidth"), 0.01, 100.0) {
            jv::set(&mut out, "relief", rel.into());
            jv::set(&mut out, "reliefWidth", o.get("reliefWidth").cloned().unwrap_or(Value::Null));
        }
    }
    Some(out)
}

/// `cleanRule(o, cleanTable)`: a whole rule, cleaned, or null.
pub fn clean_rule(o: Option<&Value>, clean_table: &dyn Fn(Option<&Value>) -> Option<Value>) -> Option<Value> {
    let tag = clean_rule_tag(o)?;
    let o = o?;
    if !num(o.get("t"), 0.01, 100.0) || !num(o.get("r"), 0.0, 1000.0) || !num(o.get("k"), 0.0, 1.0) {
        return None;
    }
    let mut out = tag;
    jv::set(&mut out, "t", o.get("t").cloned().unwrap_or(Value::Null));
    jv::set(&mut out, "r", o.get("r").cloned().unwrap_or(Value::Null));
    jv::set(&mut out, "k", o.get("k").cloned().unwrap_or(Value::Null));
    let table = if jv::truthy(o.get("table")) { clean_table(o.get("table")) } else { None };
    if let Some(table) = table {
        jv::set(&mut out, "table", table);
    }
    Some(out)
}

fn by_name(list: &mut [Value]) {
    list.sort_by(|a, b| locale_compare(&js::str_of(a.get("name")), &js::str_of(b.get("name"))));
}

/// `loadRules(storage, cleanTable)`: the kept list, sorted by name; a damaged entry is left out.
pub fn load_rules(storage: &dyn RuleStorage, clean_table: &dyn Fn(Option<&Value>) -> Option<Value>) -> Vec<Value> {
    let text = storage.get_item().filter(|s| !s.is_empty()).unwrap_or_else(|| "[]".to_string());
    let Some(Value::Array(list)) = jv::parse(&text) else { return Vec::new() };
    let mut out: Vec<Value> = list.iter().filter_map(|r| clean_rule(Some(r), clean_table)).take(MAX_RULES).collect();
    by_name(&mut out);
    out
}

fn keep(storage: &mut dyn RuleStorage, list: &[Value]) -> bool {
    storage.set_item(&jv::stringify(&Value::Array(list.to_vec())))
}

/// `saveRule(storage, rule, cleanTable)`: add a rule, or replace the one of the same name → `{ ok, list, why? }` with
/// `why` one of `bad`, `full`, `store`.
pub fn save_rule(storage: &mut dyn RuleStorage, rule: &Value, clean_table: &dyn Fn(Option<&Value>) -> Option<Value>) -> Value {
    let clean = clean_rule(Some(rule), clean_table);
    let list = load_rules(storage, clean_table);
    let Some(clean) = clean else {
        return jv::obj(vec![("ok", false.into()), ("why", "bad".into()), ("list", Value::Array(list))]);
    };
    let mut rest: Vec<Value> = list.iter().filter(|r| r.get("name") != clean.get("name")).cloned().collect();
    if rest.len() >= MAX_RULES {
        return jv::obj(vec![("ok", false.into()), ("why", "full".into()), ("list", Value::Array(list))]);
    }
    rest.push(clean);
    by_name(&mut rest);
    if keep(storage, &rest) {
        jv::obj(vec![("ok", true.into()), ("list", Value::Array(rest))])
    } else {
        jv::obj(vec![("ok", false.into()), ("why", "store".into()), ("list", Value::Array(list))])
    }
}

/// `removeRule(storage, name, cleanTable)`: the list without the rule of that name (kept).
pub fn remove_rule(storage: &mut dyn RuleStorage, name: &str, clean_table: &dyn Fn(Option<&Value>) -> Option<Value>) -> Vec<Value> {
    let next: Vec<Value> = load_rules(storage, clean_table).into_iter().filter(|r| js::str_of(r.get("name")) != name).collect();
    keep(storage, &next);
    next
}

/// `ruleFrom(f, t, { name, material, relief, reliefWidth })`: the rule a feature's own figures make.
pub fn rule_from(f: &Value, t: f64, name: &Value, material: &Value, relief: &Value, relief_width: &Value) -> Value {
    let mut o = jv::obj(vec![
        ("name", name.clone()),
        ("material", material.clone()),
        ("t", jv::num(t)),
        ("r", f.get("r").cloned().unwrap_or(Value::Null)),
        ("k", f.get("k").cloned().unwrap_or(Value::Null)),
    ]);
    if jv::truthy(f.get("table")) {
        jv::set(&mut o, "table", f.get("table").cloned().unwrap_or(Value::Null));
    }
    jv::set(&mut o, "relief", relief.clone());
    jv::set(&mut o, "reliefWidth", relief_width.clone());
    o
}

/// `applyRule(f, rule)`: copy a rule's figures into a Base flange (thickness too), a Loft, a Convert (whose thickness is
/// the solid's own) or a first-feature roll.
pub fn apply_rule(f: &mut Value, rule: &Value) {
    let ty = jv::s(f, "type").to_string();
    if ty == "sheetbase" || ty == "sheetloft" || (ty == "sheetroll" && f.get("t").is_some()) {
        jv::set(f, "t", rule.get("t").cloned().unwrap_or(Value::Null));
    }
    jv::set(f, "r", rule.get("r").cloned().unwrap_or(Value::Null));
    jv::set(f, "k", rule.get("k").cloned().unwrap_or(Value::Null));
    match rule.get("table").filter(|t| jv::truthy(Some(t))) {
        Some(t) => {
            let rows: Vec<Value> = jv::arr(t.get("rows")).iter().map(|r| Value::Array(jv::arr(Some(r)).to_vec())).collect();
            jv::set(f, "table", jv::obj(vec![("kind", t.get("kind").cloned().unwrap_or(Value::Null)), ("rows", Value::Array(rows))]));
        }
        None => jv::del(f, "table"),
    }
    jv::set(f, "rule", clean_rule_tag(Some(rule)).unwrap_or(Value::Null));
}
