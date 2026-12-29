//! view-filters.js (BimCraft 0.17.0), the logic of a view's filter rules: which keys name a view, the cleaning of rules from a file, whether an
//! element matches a rule, the rules run over a model's elements, the rules a view or its template uses, reading them from the project's
//! `CadCraft_ViewFilters` property set (given as JSON) and the rows the writers make, and `withoutKeys`. Reading a view's template from the
//! model (`followedTemplate`) and the writes themselves need the model reader and the ModelWriter and are not here.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::HashSet;

use serde_json::{Map, Value as J, json};

use crate::js::len16;
use crate::jsv::{get, jnum, jstr, num, sval, truthy};

pub const FILTERS_PSET: &str = "CadCraft_ViewFilters";
pub const FORMAT: &str = "cadcraft-viewfilters";
pub const TESTS: [&str; 6] = ["is", "isnot", "contains", "gt", "lt", "empty"];
pub const MAX_RULES: usize = 40;

fn line_free(s: &str) -> bool {
    !s.chars().any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
}
fn id22(s: &str) -> bool {
    s.len() == 22 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
}
/// `isFilterKey(k)`: `k` as `String(k || '')`.
pub fn is_filter_key(k: Option<&J>) -> bool {
    let s = if truthy(k) { sval(k) } else { String::new() };
    let view = s == "3d"
        || s.strip_prefix("3d:").is_some_and(|r| (1..=80).contains(&len16(r)) && line_free(r))
        || ["plan:", "rcp:", "section:"].iter().any(|p| s.strip_prefix(p).is_some_and(id22))
        || s.strip_prefix("callout:callout-").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        || s.strip_prefix("elevation:").is_some_and(|d| matches!(d, "north" | "east" | "south" | "west"));
    view || s.strip_prefix("tpl:").is_some_and(|r| (1..=100).contains(&len16(r)) && line_free(r))
        || matches!(k, Some(J::String(x)) if x == "ref:3d")
}
/// `tplKey(name)`.
pub fn tpl_key(name: &J) -> String {
    format!("tpl:{}", crate::jsv::sstr(Some(name)))
}
fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
/// `cleanRules(list)`: rules from untrusted data, each held to its shape, unusable ones dropped.
pub fn clean_rules(list: Option<&J>) -> Vec<J> {
    let mut out = vec![];
    for r in list.and_then(J::as_array).map_or(&[][..], Vec::as_slice) {
        if !r.is_object() {
            continue;
        }
        let Some(field) = get(r, "field").and_then(J::as_str).filter(|f| !f.is_empty() && len16(f) <= 300) else { continue };
        let Some(test) = get(r, "test").and_then(J::as_str).filter(|t| TESTS.contains(t)) else { continue };
        let hidden = matches!(get(r, "hidden"), Some(J::Bool(true)));
        let color = get(r, "color").and_then(J::as_str).filter(|c| is_hex(c)).map(str::to_ascii_lowercase);
        if !hidden && color.is_none() {
            continue;
        }
        let name = if truthy(get(r, "name")) { crate::js::slice16(&sval(get(r, "name")), 80) } else { String::new() };
        let value = if test == "empty" { String::new() } else { crate::js::slice16(&sval(get(r, "value")), 300) };
        out.push(json!({ "name": name, "field": field, "test": test, "value": value, "color": if hidden { J::Null } else { color.map_or(J::Null, |c| jstr(&c)) }, "hidden": hidden,
            "on": !matches!(get(r, "on"), Some(J::Bool(false))) }));
        if out.len() >= MAX_RULES {
            break;
        }
    }
    out
}
fn nanum(v: Option<&J>) -> f64 {
    match v {
        None | Some(J::Null) => f64::NAN,
        Some(J::String(s)) if s.is_empty() => f64::NAN,
        other => num(other),
    }
}
/// `matchRule(ix, rule, id)` with `v` = `ix.value(rule.field, id)` (None = undefined).
pub fn match_rule(v: Option<&J>, rule: &J) -> bool {
    let test = get(rule, "test").and_then(J::as_str).unwrap_or("");
    let empty = matches!(v, None | Some(J::String(_))) && v.is_none_or(|x| x.as_str() == Some(""));
    if test == "empty" {
        return empty;
    }
    if empty {
        return test == "isnot";
    }
    let s = crate::js::lower(&sval(v));
    let q = crate::js::lower(&sval(get(rule, "value")));
    let rv = nanum(get(rule, "value"));
    let is_num = matches!(v, Some(J::Number(_)));
    let same = || s == q || (is_num && rv.is_finite() && num(v) == rv);
    match test {
        "is" => same(),
        "isnot" => !same(),
        "contains" => !q.is_empty() && s.contains(&q),
        "gt" | "lt" => {
            let n = if is_num { num(v) } else { nanum(v) };
            let m = nanum(get(rule, "value"));
            n.is_finite() && m.is_finite() && if test == "gt" { n > m } else { n < m }
        }
        _ => false,
    }
}
/// `resolveFilters(ix, rules)`: `{ colorOf: [[key, color]], hidden: [key], hits: [n] }`; `ids` and `key_base` are the index's, `value(field, id)` its `value`.
pub fn resolve_filters(ids: &[i64], key_base: i64, value: &dyn Fn(&str, i64) -> Option<J>, rules: &[J]) -> J {
    let mut color_of: Vec<(i64, J)> = vec![];
    let mut hidden: Vec<i64> = vec![];
    let mut hits = vec![0usize; rules.len()];
    let on = rules.iter().filter(|r| !matches!(get(r, "on"), Some(J::Bool(false)))).count();
    if on > 0 {
        for &id in ids {
            for (i, r) in rules.iter().enumerate() {
                if matches!(get(r, "on"), Some(J::Bool(false))) {
                    continue;
                }
                let field = get(r, "field").and_then(J::as_str).unwrap_or("");
                if !match_rule(value(field, id).as_ref(), r) {
                    continue;
                }
                let key = key_base + id;
                if truthy(get(r, "hidden")) {
                    if !hidden.contains(&key) {
                        hidden.push(key);
                    }
                } else {
                    let c = get(r, "color").cloned().unwrap_or(J::Null);
                    match color_of.iter_mut().find(|(k, _)| *k == key) {
                        Some(e) => e.1 = c,
                        None => color_of.push((key, c)),
                    }
                }
                hits[i] += 1;
                break;
            }
        }
    }
    json!({ "colorOf": color_of.into_iter().map(|(k, c)| json!([k, c])).collect::<Vec<_>>(), "hidden": hidden, "hits": hits.into_iter().map(|h| jnum(h as f64)).collect::<Vec<_>>() })
}
/// The text kept for a view's rules.
pub fn text(rules: &[J]) -> String {
    json!({ "format": FORMAT, "version": 1, "rules": rules }).to_string()
}
/// `readViewFilters(w)`: view key to its cleaned rules, in the order of the property set (given as JSON).
pub fn read_view_filters(ps: Option<&J>) -> Vec<(String, Vec<J>)> {
    let mut out = vec![];
    for (k, v) in ps.and_then(J::as_object).into_iter().flatten() {
        if !is_filter_key(Some(&jstr(k))) || !truthy(Some(v)) {
            continue;
        }
        let Some(o) = serde_json::from_str::<J>(&sval(Some(v))).ok().filter(|o| !o.is_null()) else { continue };
        if o.get("format").and_then(J::as_str) != Some(FORMAT) {
            continue;
        }
        let rules = clean_rules(o.get("rules"));
        if !rules.is_empty() {
            out.push((k.clone(), rules));
        }
    }
    out
}
/// `setFiltersIn(w, key, rules)`: the rows it writes; Err is the error key.
pub fn set_filters_rows(key: &str, rules: Option<&J>) -> Result<J, String> {
    if !is_filter_key(Some(&jstr(key))) {
        return Err("model.err.filter.view".into());
    }
    let r = if truthy(rules) { clean_rules(rules) } else { vec![] };
    Ok(json!([[key, "IFCTEXT", if r.is_empty() { String::new() } else { text(&r) }]]))
}
/// `copyFiltersIn(w, from, to)`: `(rows, 1)` or None (0).
pub fn copy_filters_rows(ps: Option<&J>, from: &str, to: &str) -> Option<J> {
    let r = read_view_filters(ps).into_iter().find(|(k, _)| k == from).map(|x| x.1)?;
    is_filter_key(Some(&jstr(to))).then(|| json!([[to, "IFCTEXT", text(&r)]]))
}
/// `effectiveFilters(map, key, tplName)`: `{ rules, by }`.
pub fn effective_filters(map: &[(String, Vec<J>)], key: &str, tpl_name: Option<&J>) -> J {
    let find = |k: &str| map.iter().find(|(m, _)| m == k).map(|x| x.1.clone());
    let t = if truthy(tpl_name) { tpl_name.and_then(|n| find(&tpl_key(n))) } else { None };
    match t {
        Some(r) => json!({ "rules": r, "by": tpl_name }),
        None => json!({ "rules": find(key).unwrap_or_default(), "by": "" }),
    }
}
/// `withoutKeys(view, keys)`: a projected view without the elements in `keys` (a copy); lines are `[x0, y0, x1, y1, key]`, cuts and faces carry `key`.
pub fn without_keys(view: &J, keys: &HashSet<i64>) -> J {
    if !truthy(Some(view)) || keys.is_empty() {
        return view.clone();
    }
    let mut out: Map<String, J> = view.as_object().cloned().unwrap_or_default();
    let has = |v: Option<&J>| matches!(v, Some(J::Number(n)) if n.as_f64().is_some_and(|f| f.fract() == 0.0 && keys.contains(&(f as i64))));
    for f in ["lines", "fadedLines", "demoLines"] {
        if let Some(J::Array(a)) = view.get(f) {
            out.insert(f.into(), J::Array(a.iter().filter(|l| !has(l.get(4))).cloned().collect()));
        }
    }
    for f in ["cuts", "fadedCuts", "demoCuts", "faces"] {
        if let Some(J::Array(a)) = view.get(f) {
            out.insert(f.into(), J::Array(a.iter().filter(|c| !has(c.get("key"))).cloned().collect()));
        }
    }
    J::Object(out)
}
