//! layerfilters.js (CadCraft 0.12.1, ORS2.2): saved layer filters by rule. A filter is a name and a rule; the Layers
//! panel lists the layers a chosen filter matches. The rule is looked at again whenever the list is drawn, so a new
//! layer, or a layer whose name or switches change, joins or leaves by itself (a layer group is a fixed list instead).
//!
//! ```text
//! rule { pattern: "WALL*, *-DIM"   names, * and ? wild, comma or ; between, case does not matter, "" = any
//!        color: null | ACI number | "#rrggbb"
//!        linetype: pattern | null
//!        on, frozen, locked, plot: true | false | null (any) }
//! ```
//!
//! The records live in `doc.meta.layerFilters` (0.12.1 keeps them in its own drawing record, so they travel with the
//! file). The filter **in use** is a view of the window, not drawing data: the caller passes it to
//! [`visible_by_filter`].
//!
//! CadCraft 0.14.0 (MW.371), filters inside filters: a filter may have a `parent` (the name of another filter); it
//! lists only the layers that pass its own rule and every rule above it. [`filter_tree`] gives the filters parents
//! first, [`parent_of`] a filter's parent, [`set_parent`] puts a filter inside another or at the top. A filter cannot be
//! inside itself or inside one of its own filters; deleting a filter moves the filters inside it up one level, and
//! they follow a renamed parent. The record with its parent is [`Nested`]; [`Filter`] stays the name and the rule.

use std::string::{String, ToString};
use std::vec::Vec;

use serde_json::Value;

use crate::Obj;
use crate::doc::{Doc, Layer};
use crate::entity::Color;

/// 0.12.1's cap: 200 saved filters.
pub const MAX: usize = 200;

/// The colour a rule asks for: an ACI number or `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorKey {
    /// an ACI index, 0..=256
    Num(i64),
    /// `#rrggbb`, lower case
    Hex(String),
}

fn name_of(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_control() {
            continue;
        }
        out.push(ch);
        if out.len() >= 64 {
            break;
        }
    }
    out.trim().to_string()
}

fn text_of(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_control() {
            continue;
        }
        out.push(ch);
        if out.len() >= 255 {
            break;
        }
    }
    out
}

/// One filter's rule, cleaned: `pattern ""` matches any name, `None` on a switch means "any".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    pub pattern: String,
    pub color: Option<ColorKey>,
    pub linetype: Option<String>,
    pub on: Option<bool>,
    pub frozen: Option<bool>,
    pub locked: Option<bool>,
    pub plot: Option<bool>,
}

fn tri(v: Option<&Value>) -> Option<bool> {
    match v {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn is_hex(s: &str) -> bool {
    let t = s.trim();
    t.len() == 7 && t.starts_with('#') && t.get(1..).is_some_and(|h| h.chars().all(|c| c.is_ascii_hexdigit()))
}

/// 0.12.1 `cleanRule`: an object made safe, with every field present.
pub fn clean_rule(v: &Value) -> Rule {
    let o = v.as_object();
    let get = |k: &str| o.and_then(|m| m.get(k));
    let color = match get("color") {
        Some(Value::String(s)) if is_hex(s) => Some(ColorKey::Hex(s.trim().to_lowercase())),
        Some(Value::Number(n)) => n.as_i64().filter(|i| (0..=256).contains(i)).map(ColorKey::Num),
        _ => None,
    };
    Rule {
        pattern: text_of(get("pattern").and_then(Value::as_str).unwrap_or("")),
        color,
        linetype: get("linetype").and_then(Value::as_str).map(text_of).filter(|s| !s.is_empty()),
        on: tri(get("on")),
        frozen: tri(get("frozen")),
        locked: tri(get("locked")),
        plot: tri(get("plot")),
    }
}

impl Rule {
    pub fn to_value(&self) -> Value {
        let mut m = Obj::new();
        m.insert("pattern".into(), Value::String(self.pattern.clone()));
        m.insert(
            "color".into(),
            match &self.color {
                Some(ColorKey::Num(n)) => Value::Number((*n).into()),
                Some(ColorKey::Hex(h)) => Value::String(h.clone()),
                None => Value::Null,
            },
        );
        m.insert("linetype".into(), self.linetype.clone().map_or(Value::Null, Value::String));
        for (k, v) in [("on", self.on), ("frozen", self.frozen), ("locked", self.locked), ("plot", self.plot)] {
            m.insert(k.into(), v.map_or(Value::Null, Value::Bool));
        }
        Value::Object(m)
    }
}

/// One saved filter: a name and a rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub name: String,
    pub rule: Rule,
}

impl Filter {
    pub fn to_value(&self) -> Value {
        let mut m = Obj::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("rule".into(), self.rule.to_value());
        Value::Object(m)
    }
}

/// One saved filter as 0.14.0 keeps it: the name, the rule, and the filter it is inside (None: the top level).
#[derive(Clone, Debug, PartialEq)]
pub struct Nested {
    pub filter: Filter,
    pub parent: Option<String>,
}

impl Nested {
    pub fn to_value(&self) -> Value {
        let mut v = self.filter.to_value();
        if let (Some(m), Some(p)) = (v.as_object_mut(), &self.parent) {
            m.insert("parent".into(), Value::String(p.clone()));
        }
        v
    }
}

/// The deepest a filter may sit inside others (the reference walks 64 parents up and no further).
const MAX_DEPTH: usize = 64;

fn at_name(list: &[Nested], name: &str) -> Option<usize> {
    list.iter().position(|f| f.filter.name.eq_ignore_ascii_case(name))
}
/// `byName(doc, name)` over a cleaned list.
fn by_name<'a>(list: &'a [Nested], name: &str) -> Option<&'a Nested> {
    at_name(list, name).and_then(|i| list.get(i))
}

/// 0.14.0 `cleanFilters`: an array made safe, names case-insensitively unique, 200 at most; a parent that is not in
/// the list, or that leads back to the filter itself (or sits more than 64 deep), is dropped: a drawing from outside is
/// never trusted.
pub fn clean_nested(v: &Value) -> Vec<Nested> {
    let Some(list) = v.as_array() else { return Vec::new() };
    let mut out: Vec<Nested> = Vec::new();
    for f in list.iter().take(MAX) {
        let name = name_of(f.get("name").and_then(Value::as_str).unwrap_or(""));
        if name.is_empty() || out.iter().any(|o| o.filter.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let parent = Some(name_of(f.get("parent").and_then(Value::as_str).unwrap_or("")))
            .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(&name));
        out.push(Nested { filter: Filter { name, rule: clean_rule(f.get("rule").unwrap_or(&Value::Null)) }, parent });
    }
    // one filter after the other, as the reference does: a parent dropped here opens a loop for the filters after it
    for i in 0..out.len() {
        let Some(parent) = out.get(i).and_then(|f| f.parent.clone()) else { continue };
        let mut up = at_name(&out, &parent);
        let mut bad = up.is_none();
        let mut n = 0usize;
        while let (Some(u), false) = (up, bad) {
            n = n.saturating_add(1);
            if u == i || n > MAX_DEPTH {
                bad = true;
            } else {
                up = out.get(u).and_then(|f| f.parent.as_deref()).and_then(|p| at_name(&out, p));
            }
        }
        if bad && let Some(f) = out.get_mut(i) {
            f.parent = None;
        }
    }
    out
}

/// `cleanFilters` without the parents: the names and rules.
pub fn clean_filters(v: &Value) -> Vec<Filter> {
    clean_nested(v).into_iter().map(|n| n.filter).collect()
}

/// Every saved filter, cleaned (`filtersOf(doc)`).
pub fn filters(doc: &Doc) -> Vec<Filter> {
    doc.meta.get("layerFilters").map(clean_filters).unwrap_or_default()
}

/// Every saved filter with the filter it is inside, cleaned.
pub fn nested(doc: &Doc) -> Vec<Nested> {
    doc.meta.get("layerFilters").map(clean_nested).unwrap_or_default()
}

pub fn get<'a>(list: &'a [Filter], name: &str) -> Option<&'a Filter> {
    list.iter().find(|f| f.name.eq_ignore_ascii_case(name.trim()))
}

/// Does a name match a pattern list ("WALL*, *-DIM": comma/semicolon between, `*` any run, `?` one character, case
/// does not matter; an empty pattern matches every name)?
pub fn name_matches(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return true;
    }
    parts.iter().any(|p| glob(p, name))
}

fn glob(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().flat_map(char::to_lowercase).collect();
    let n: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        match p.get(pi) {
            Some('*') => {
                star = Some((pi, ni));
                pi = pi.saturating_add(1);
            }
            Some('?') => {
                pi = pi.saturating_add(1);
                ni = ni.saturating_add(1);
            }
            Some(c) if *c == n.get(ni).copied().unwrap_or('\0') => {
                pi = pi.saturating_add(1);
                ni = ni.saturating_add(1);
            }
            _ => {
                let Some((sp, sn)) = star else { return false };
                pi = sp.saturating_add(1);
                ni = sn.saturating_add(1);
                star = Some((sp, ni));
            }
        }
    }
    while p.get(pi) == Some(&'*') {
        pi = pi.saturating_add(1);
    }
    pi == p.len()
}

/// The layer's colour as a rule sees it (0.12.1: `color ?? 7`).
fn layer_color(layer: &Layer) -> Value {
    match &layer.color {
        Color::Null => Value::from(7),
        Color::Num(n) => Value::from(*n),
        Color::Str(s) => Value::String(s.to_lowercase()),
    }
}

fn same_color(a: &Value, b: &ColorKey) -> bool {
    match (a, b) {
        (Value::Number(n), ColorKey::Num(k)) => n.as_f64().is_some_and(|f| f == *k as f64),
        (Value::String(s), ColorKey::Hex(h)) => s.eq_ignore_ascii_case(h),
        _ => false,
    }
}

/// Does one layer match a rule? `color` compares the layer's own colour; the switches compare the drawing's flags.
pub fn layer_matches(layer: &Layer, rule: &Rule) -> bool {
    if !rule.pattern.is_empty() && !name_matches(&rule.pattern, &layer.name) {
        return false;
    }
    if let Some(want) = &rule.color
        && !same_color(&layer_color(layer), want)
    {
        return false;
    }
    if let Some(pat) = &rule.linetype {
        let lt = layer.linetype.clone().unwrap_or_else(|| "Continuous".to_string());
        if !name_matches(pat, &lt) {
            return false;
        }
    }
    if let Some(want) = rule.on
        && (layer.on != want)
    {
        return false;
    }
    if let Some(want) = rule.frozen
        && layer.frozen != want
    {
        return false;
    }
    if let Some(want) = rule.locked
        && layer.locked != want
    {
        return false;
    }
    if let Some(want) = rule.plot
        && layer.plot != want
    {
        return false;
    }
    true
}

/// The layer names a filter (or a bare rule) matches, in drawing order (`matchingLayers`).
pub fn matching_layers(doc: &Doc, rule: &Rule) -> Vec<String> {
    doc.layers.values().filter(|l| layer_matches(l, rule)).map(|l| l.name.clone()).collect()
}

/// `chainRules(doc, f)`: the rules of a filter and of every filter above it (the filter's own first).
fn chain_rules<'a>(list: &'a [Nested], f: &'a Nested) -> Vec<&'a Rule> {
    let mut out = vec![&f.filter.rule];
    let mut up = f.parent.as_deref().and_then(|p| by_name(list, p));
    let mut n = 0usize;
    while let Some(u) = up {
        n = n.saturating_add(1);
        if n > MAX_DEPTH {
            break;
        }
        out.push(&u.filter.rule);
        up = u.parent.as_deref().and_then(|p| by_name(list, p));
    }
    out
}

/// The names a filter with this name matches: the layers that pass its own rule and every rule above it; an unknown
/// name matches everything (`matchingLayers(doc, name)`).
pub fn matching_named(doc: &Doc, name: &str) -> Vec<String> {
    let list = nested(doc);
    match by_name(&list, name.trim()) {
        Some(f) => {
            let rules = chain_rules(&list, f);
            doc.layers.values().filter(|l| rules.iter().all(|r| layer_matches(l, r))).map(|l| l.name.clone()).collect()
        }
        None => doc.layers.keys().cloned().collect(),
    }
}

/// `parentOf(doc, name)`: the filter a filter is inside, or None (the top level, or no such filter).
pub fn parent_of(doc: &Doc, name: &str) -> Option<String> {
    let list = nested(doc);
    by_name(&list, name).and_then(|f| f.parent.clone())
}

/// One row of the tree: a filter and how deep it sits (0: the top level).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub name: String,
    pub depth: usize,
}

/// `filterTree(doc)`: the filters as a tree, parents first, each followed by the filters inside it.
pub fn filter_tree(doc: &Doc) -> Vec<TreeRow> {
    let list = nested(doc);
    let mut out: Vec<TreeRow> = Vec::new();
    let mut seen = vec![false; list.len()];
    // the rows still to walk, the next one on top: (index, depth)
    let top = |f: &Nested| f.parent.as_deref().is_none_or(|p| by_name(&list, p).is_none());
    let mut stack: Vec<(usize, usize)> = list.iter().enumerate().filter(|(_, f)| top(f)).map(|(i, _)| (i, 0)).rev().collect();
    while let Some((i, depth)) = stack.pop() {
        let (Some(f), Some(false)) = (list.get(i), seen.get(i).copied()) else { continue };
        if let Some(s) = seen.get_mut(i) {
            *s = true;
        }
        out.push(TreeRow { name: f.filter.name.clone(), depth });
        let inside = |k: &Nested| k.parent.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&f.filter.name));
        stack.extend(list.iter().enumerate().filter(|(_, k)| inside(k)).map(|(j, _)| (j, depth.saturating_add(1))).rev());
    }
    // (a cleaned list has no loop; anything the walk did not reach is listed at the top, as the reference does)
    for (i, f) in list.iter().enumerate() {
        if seen.get(i) == Some(&false) {
            out.push(TreeRow { name: f.filter.name.clone(), depth: 0 });
        }
    }
    out
}

/// `below(doc, name, maybe)`: is `maybe` the filter `name` itself or a filter inside it, at any depth?
fn below(list: &[Nested], name: &str, maybe: &str) -> bool {
    let mut up = by_name(list, maybe);
    let mut n = 0usize;
    while let Some(u) = up {
        n = n.saturating_add(1);
        if n > MAX_DEPTH {
            break;
        }
        if u.filter.name.eq_ignore_ascii_case(name) {
            return true;
        }
        up = u.parent.as_deref().and_then(|p| by_name(list, p));
    }
    false
}

fn put(doc: &mut Doc, list: &[Nested]) -> Result<(), crate::DocError> {
    let mut patch = Obj::new();
    patch.insert(
        "layerFilters".into(),
        if list.is_empty() { Value::Null } else { Value::Array(list.iter().map(Nested::to_value).collect()) },
    );
    doc.set_meta(&patch)
}

/// What `save` did (0.12.1's `{ ok, error? }`).
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub name: String,
    pub replaced: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SaveError {
    /// the name was empty
    Name,
    /// 200 filters already
    Many,
    /// the filter it should go inside does not exist, is the filter itself, or is one of its own filters
    Parent,
}

/// Where a saved filter goes (0.14.0 `saveFilter`'s `parent`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside<'a> {
    /// where it is now (a new filter: the top level)
    Keep,
    /// the top level
    Top,
    /// inside the filter with this name
    Filter(&'a str),
}

/// Add a filter, or replace the one with that name (any case), where it is; one undo step (`put` runs inside a change).
pub fn save(doc: &mut Doc, name: &str, rule: &Rule) -> Result<Saved, SaveError> {
    save_in(doc, name, rule, Inside::Keep)
}

/// 0.14.0 `saveFilter(doc, name, rule, parent)`: add or replace a filter and say which filter it is inside.
pub fn save_in(doc: &mut Doc, name: &str, rule: &Rule, inside: Inside) -> Result<Saved, SaveError> {
    let n = name_of(name);
    if n.is_empty() {
        return Err(SaveError::Name);
    }
    let list = nested(doc);
    let at = at_name(&list, &n);
    let had = at.and_then(|i| list.get(i));
    let name = had.map_or(n, |f| f.filter.name.clone());
    let want = match inside {
        Inside::Keep => had.and_then(|f| f.parent.clone()),
        Inside::Top => None,
        Inside::Filter(p) => Some(p.to_string()).filter(|p| !p.is_empty()),
    };
    let parent = match want {
        None => None,
        Some(w) => match by_name(&list, &w) {
            Some(pf) if !pf.filter.name.eq_ignore_ascii_case(&name) && !below(&list, &name, &pf.filter.name) => {
                Some(pf.filter.name.clone())
            }
            _ => return Err(SaveError::Parent),
        },
    };
    if at.is_none() && list.len() >= MAX {
        return Err(SaveError::Many);
    }
    let mut next = list;
    let filter = Nested { filter: Filter { name, rule: rule.clone() }, parent };
    match at {
        Some(i) => {
            if let Some(slot) = next.get_mut(i) {
                *slot = filter.clone();
            }
        }
        None => next.push(filter.clone()),
    }
    put(doc, &next).map_err(|_| SaveError::Name)?;
    Ok(Saved { name: filter.filter.name, replaced: at.is_some() })
}

/// `deleteFilter`: the filters inside the deleted one move up one level.
pub fn delete(doc: &mut Doc, name: &str) -> Result<bool, crate::DocError> {
    let list = nested(doc);
    let gone = by_name(&list, name).cloned();
    let next: Vec<Nested> = list
        .iter()
        .filter(|f| !f.filter.name.eq_ignore_ascii_case(name))
        .map(|f| {
            let mut f = f.clone();
            if let Some(g) = &gone
                && f.parent.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&g.filter.name))
            {
                f.parent = g.parent.clone();
            }
            f
        })
        .collect();
    if next.len() == list.len() {
        return Ok(false);
    }
    put(doc, &next)?;
    Ok(true)
}

/// `renameFilter`: the filters inside it follow the new name.
pub fn rename(doc: &mut Doc, from: &str, to: &str) -> Result<bool, crate::DocError> {
    let n = name_of(to);
    let list = nested(doc);
    if n.is_empty() || list.iter().any(|f| f.filter.name.eq_ignore_ascii_case(&n) && !f.filter.name.eq_ignore_ascii_case(from)) {
        return Ok(false);
    }
    let Some(at) = at_name(&list, from) else {
        return Ok(false);
    };
    let mut next = list;
    for f in &mut next {
        if f.parent.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(from)) {
            f.parent = Some(n.clone());
        }
    }
    if let Some(f) = next.get_mut(at) {
        f.filter.name = n;
    }
    put(doc, &next)?;
    Ok(true)
}

/// Why `set_parent` refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParentError {
    /// there is no filter with that name
    Missing,
    /// the filter it should go inside does not exist, is the filter itself, or is one of its own filters
    Parent,
}

/// 0.14.0 `setParent(doc, name, parent)`: put a filter inside another (its name) or at the top (None); one undo step
/// (`put` runs inside a change).
pub fn set_parent(doc: &mut Doc, name: &str, parent: Option<&str>) -> Result<Result<(), ParentError>, crate::DocError> {
    let list = nested(doc);
    let Some(at) = at_name(&list, name) else { return Ok(Err(ParentError::Missing)) };
    let own = list.get(at).map(|f| f.filter.name.clone()).unwrap_or_default();
    let parent = match parent.filter(|p| !p.is_empty()) {
        None => None,
        Some(p) => match by_name(&list, p) {
            Some(pf) if !pf.filter.name.eq_ignore_ascii_case(&own) && !below(&list, &own, &pf.filter.name) => Some(pf.filter.name.clone()),
            _ => return Ok(Err(ParentError::Parent)),
        },
    };
    let mut next = list;
    if let Some(f) = next.get_mut(at) {
        f.parent = parent;
    }
    put(doc, &next)?;
    Ok(Ok(()))
}

/// The layer names the filter in use lets through (all of them when none is in use) — 0.12.1 `visibleByFilter`.
pub fn visible_by_filter(doc: &Doc, active: Option<&str>, names: &[String]) -> Vec<String> {
    let Some(a) = active else { return names.to_vec() };
    let ok = matching_named(doc, a);
    names.iter().filter(|n| ok.iter().any(|m| m == *n)).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layer(v: Value) -> Layer {
        Layer::from_value(&v)
    }

    #[test]
    fn a_pattern_is_a_list_of_wildcards_case_does_not_matter() {
        assert!(name_matches("WALL*, *-DIM", "Walls"));
        assert!(name_matches("WALL*, *-DIM", "A-DIM"));
        assert!(!name_matches("WALL*, *-DIM", "Floor"));
        assert!(name_matches("", "anything"), "an empty pattern matches every name");
        assert!(name_matches("A?C", "abc"), "? is one character");
        assert!(!name_matches("A?C", "abbc"));
        assert!(name_matches("a;b", "B"), "; separates too");
        // the glob has to survive the backslash-free special characters a name may hold
        assert!(name_matches("A.B", "a.b"));
        assert!(!name_matches("A.B", "axb"));
    }

    #[test]
    fn a_rule_is_cleaned_the_way_the_reference_cleans_it() {
        let r = clean_rule(&json!({"pattern": " WALL*\u{0}", "color": "#AABBCC", "linetype": "", "on": true, "frozen": "yes"}));
        assert_eq!(r.pattern, " WALL*", "control characters go, the rest stays (the reference only strips them)");
        assert_eq!(r.color, Some(ColorKey::Hex("#aabbcc".to_string())));
        assert_eq!(r.linetype, None, "an empty linetype is any");
        assert_eq!(r.on, Some(true));
        assert_eq!(r.frozen, None, "only a real boolean counts");
        let r = clean_rule(&json!({"color": 300}));
        assert_eq!(r.color, None, "an ACI outside 0..=256 is dropped");
        let r = clean_rule(&json!({"color": 7}));
        assert_eq!(r.color, Some(ColorKey::Num(7)));
    }

    #[test]
    fn a_layer_matches_its_colour_linetype_and_switches() {
        let l =
            layer(json!({"name": "WALLS", "color": 1, "linetype": "DASHED", "on": false, "frozen": true, "locked": false, "plot": true}));
        assert!(layer_matches(&l, &clean_rule(&json!({"pattern": "wall*"}))));
        assert!(layer_matches(&l, &clean_rule(&json!({"color": 1}))));
        assert!(!layer_matches(&l, &clean_rule(&json!({"color": 2}))));
        assert!(layer_matches(&l, &clean_rule(&json!({"linetype": "dash*"}))));
        assert!(!layer_matches(&l, &clean_rule(&json!({"linetype": "Cont*"}))));
        assert!(layer_matches(&l, &clean_rule(&json!({"on": false, "frozen": true, "locked": false, "plot": true}))));
        assert!(!layer_matches(&l, &clean_rule(&json!({"on": true}))));
        // a layer with no linetype is Continuous, as the reference assumes
        let plain = layer(json!({"name": "0", "color": 7}));
        assert!(layer_matches(&plain, &clean_rule(&json!({"linetype": "continuous", "color": 7}))));
    }

    #[test]
    fn filters_are_unique_by_name_and_capped() {
        let v = json!([
            {"name": "Walls", "rule": {"pattern": "W*"}},
            {"name": " walls ", "rule": {"pattern": "X*"}},
            {"rule": {"pattern": "Y*"}},
            {"name": "Dims", "rule": {"pattern": "*DIM"}}
        ]);
        let list = clean_filters(&v);
        assert_eq!(list.len(), 2, "the second Walls is dropped, the nameless one too");
        assert_eq!(list[0].name, "Walls");
        assert_eq!(list[1].name, "Dims");
        assert_eq!(list[0].rule.pattern, "W*");
    }

    #[test]
    fn save_replace_delete_and_rename_are_one_undo_step_each() {
        let mut d = Doc::default();
        d.change("TEST", |d| {
            let r = clean_rule(&json!({"pattern": "W*"}));
            save(d, "Walls", &r).expect("saved");
            save(d, "Dims", &clean_rule(&json!({"pattern": "*DIM"}))).expect("saved");
            Ok(())
        })
        .unwrap();
        let list = filters(&d);
        assert_eq!(list.len(), 2);
        // replacing keeps the existing spelling
        let ok = d.change("TEST", |d| Ok(save(d, "walls", &clean_rule(&json!({"pattern": "WALL*"}))).expect("replaced"))).unwrap();
        assert!(ok.replaced);
        assert_eq!(ok.name, "Walls");
        assert_eq!(filters(&d)[0].rule.pattern, "WALL*");
        // rename refuses a taken name, accepts a free one
        let refused = d.change("TEST", |d| Ok(rename(d, "Walls", "dims"))).unwrap().unwrap();
        assert!(!refused);
        let done = d.change("TEST", |d| Ok(rename(d, "Walls", "Outer walls"))).unwrap().unwrap();
        assert!(done);
        assert_eq!(filters(&d)[0].name, "Outer walls");
        // delete
        let gone = d.change("TEST", |d| Ok(delete(d, "dims"))).unwrap().unwrap();
        assert!(gone);
        assert_eq!(filters(&d).len(), 1);
        let not_there = d.change("TEST", |d| Ok(delete(d, "nope"))).unwrap().unwrap();
        assert!(!not_there);
    }

    /// The reference's own test of 0.14.0's filters inside filters (`tests/tools/cadcraft-test/laytrans.mjs`, "layer
    /// filters inside filters"), step for step.
    #[test]
    fn a_filter_inside_another_lists_the_layers_that_pass_every_rule_above_it() {
        let mut d = Doc::default();
        d.load(&json!({"layers": [
            {"name": "A-WALL", "color": 1, "on": true}, {"name": "A-WALL-FIRE", "color": 1, "on": true}, {"name": "A-DOOR", "color": 2, "on": true},
            {"name": "S-BEAM", "color": 1, "on": true}, {"name": "A-WALL-OFF", "color": 1, "on": false}
        ]}));
        let rule = |v: Value| clean_rule(&v);
        let sorted = |d: &Doc, name: &str| {
            let mut m = matching_named(d, name);
            m.sort();
            m
        };
        let depth = |d: &Doc| d.undo_stack.len();
        d.change("LAYER FILTER", |d| Ok(save(d, "Architecture", &rule(json!({"pattern": "A-*"}))))).unwrap().expect("saved");
        let r = d.change("LAYER FILTER", |d| Ok(save_in(d, "Red", &rule(json!({"color": 1})), Inside::Filter("Architecture")))).unwrap();
        assert!(r.is_ok() && parent_of(&d, "Red").as_deref() == Some("Architecture"), "a filter can be made inside another");
        assert_eq!(sorted(&d, "Red"), ["A-WALL", "A-WALL-FIRE", "A-WALL-OFF"], "it lists only the layers that pass both rules");
        d.change("LAYER FILTER", |d| Ok(save_in(d, "On", &rule(json!({"on": true})), Inside::Filter("Red")))).unwrap().expect("saved");
        assert_eq!(sorted(&d, "On"), ["A-WALL", "A-WALL-FIRE"], "three deep: all three rules apply");
        let tree = |d: &Doc| filter_tree(d).iter().map(|x| format!("{}{}", x.depth, x.name)).collect::<Vec<_>>();
        assert_eq!(tree(&d), ["0Architecture", "1Red", "2On"], "the tree: parents first, children indented");
        // a filter cannot go inside itself or inside one of its own filters; a refusal is no undo step
        let u = depth(&d);
        assert_eq!(d.change("T", |d| set_parent(d, "Architecture", Some("On"))).unwrap(), Err(ParentError::Parent));
        assert_eq!(d.change("T", |d| set_parent(d, "Red", Some("Red"))).unwrap(), Err(ParentError::Parent));
        let again = d.change("T", |d| Ok(save_in(d, "Architecture", &rule(json!({"pattern": "A-*"})), Inside::Filter("Red")))).unwrap();
        assert_eq!(again, Err(SaveError::Parent));
        let nope = d.change("T", |d| Ok(save_in(d, "Red", &rule(json!({"color": 1})), Inside::Filter("Nope")))).unwrap();
        assert_eq!(nope, Err(SaveError::Parent), "a parent that does not exist is refused");
        assert_eq!(d.change("T", |d| set_parent(d, "Nope", None)).unwrap(), Err(ParentError::Missing));
        assert_eq!(depth(&d), u);
        d.change("LAYER FILTER", |d| Ok(save(d, "Red", &rule(json!({"color": 1}))))).unwrap().expect("saved");
        assert_eq!(parent_of(&d, "Red").as_deref(), Some("Architecture"), "saving again without naming a parent keeps it");
        let u = depth(&d);
        d.change("LAYER FILTER", |d| set_parent(d, "Red", None)).unwrap().expect("moved");
        assert!(depth(&d) == u + 1 && parent_of(&d, "Red").is_none(), "moving it to the top is one undo step");
        assert_eq!(tree(&d), ["0Architecture", "0Red", "1On"]);
        d.undo();
        assert_eq!(parent_of(&d, "Red").as_deref(), Some("Architecture"), "undo puts it back inside");
        assert!(d.change("LAYER FILTER", |d| rename(d, "Architecture", "Arch")).unwrap());
        assert_eq!(parent_of(&d, "Red").as_deref(), Some("Arch"), "the filters inside follow a renamed parent");
        assert!(d.change("LAYER FILTER", |d| delete(d, "Red")).unwrap());
        assert_eq!(parent_of(&d, "On").as_deref(), Some("Arch"), "deleting a filter moves the filters inside it up one level");
        assert_eq!(sorted(&d, "On"), ["A-DOOR", "A-WALL", "A-WALL-FIRE"]);
        // saving at the top takes it out; a name alone still finds the rule's own layers
        d.change("LAYER FILTER", |d| Ok(save_in(d, "On", &rule(json!({"on": true})), Inside::Top))).unwrap().expect("saved");
        assert_eq!(sorted(&d, "On"), ["0", "A-DOOR", "A-WALL", "A-WALL-FIRE", "S-BEAM"]);
        assert_eq!(filters(&d).len(), nested(&d).len(), "the plain list holds the same filters, without their parents");
    }

    /// laytrans.mjs: "a loop is cut open, a filter inside itself and a missing parent are dropped" and "a good parent is
    /// kept (any case)"; the depth limit is the reference's (64 parents up) run under node on the same list.
    #[test]
    fn parents_from_outside_are_never_trusted() {
        let bad = clean_nested(&json!([
            {"name": "A", "rule": {}, "parent": "B"}, {"name": "B", "rule": {}, "parent": "A"}, {"name": "C", "rule": {}, "parent": "C"},
            {"name": "D", "rule": {}, "parent": "Missing"}, {"name": "E", "rule": {}, "parent": "A"}
        ]));
        let kept: Vec<String> = bad.iter().filter_map(|f| f.parent.as_ref().map(|p| format!("{}>{p}", f.filter.name))).collect();
        assert_eq!(kept, ["B>A", "E>A"]);
        let good = clean_nested(&json!([{"name": "A", "rule": {}}, {"name": "B", "rule": {}, "parent": "a"}]));
        assert_eq!(good[1].parent.as_deref(), Some("a"));
        assert_eq!(good[1].to_value()["parent"], json!("a"));
        assert!(good[0].to_value().get("parent").is_none());
        // a chain of 70: F0 at the top, F1 inside it, … Only the filters with at most 64 filters above them keep their parent
        let chain: Vec<Value> = (0..70)
            .map(|i| {
                if i == 0 {
                    json!({"name": "F0", "rule": {}})
                } else {
                    json!({"name": format!("F{i}"), "rule": {}, "parent": format!("F{}", i - 1)})
                }
            })
            .collect();
        let cleaned = clean_nested(&Value::Array(chain));
        let cut: Vec<&str> = cleaned.iter().filter(|f| f.parent.is_none()).map(|f| f.filter.name.as_str()).collect();
        assert_eq!(cut, ["F0", "F65"]);
    }

    #[test]
    fn the_filter_in_use_narrows_the_list_and_an_unknown_one_does_not() {
        let mut d = Doc::default();
        d.change("TEST", |d| {
            save(d, "Off", &clean_rule(&json!({"on": false}))).expect("saved");
            Ok(())
        })
        .unwrap();
        let names: Vec<String> = d.layers.keys().cloned().collect();
        let all = visible_by_filter(&d, None, &names);
        assert_eq!(all.len(), names.len(), "no filter: everything");
        let none = visible_by_filter(&d, Some("Off"), &names);
        assert!(none.iter().all(|n| !d.layers.get(n).expect("a layer").on), "only the layers that are off");
        let unknown = visible_by_filter(&d, Some("No such"), &names);
        assert_eq!(unknown.len(), names.len(), "an unknown name matches everything");
    }
}
