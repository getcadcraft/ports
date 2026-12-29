//! pens.js (the pure part) — a view's pen and line overrides: clean an override, pick the pen for an element, colour 3D by pen,
//! and the line style a view is drawn with.

use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{get, jnum, jstr, num, sval, truthy};

pub const WEIGHTS: [f64; 6] = [0.5, 1.0, 1.75, 2.5, 4.0, 6.0];
pub const DASHES: [&str; 3] = ["solid", "dash", "dot"];
pub const PEN_CLASSES: [&str; 20] = [
    "IfcSlab",
    "IfcRoof",
    "IfcCovering",
    "IfcColumn",
    "IfcBeam",
    "IfcMember",
    "IfcPlate",
    "IfcStair",
    "IfcRamp",
    "IfcRailing",
    "IfcCurtainWall",
    "IfcFurniture",
    "IfcFurnishingElement",
    "IfcFlowTerminal",
    "IfcLightFixture",
    "IfcSanitaryTerminal",
    "IfcPipeSegment",
    "IfcDuctSegment",
    "IfcBuildingElementProxy",
    "IfcSpace",
];
pub const VIEWPENS_PSET: &str = "CadCraft_ViewPens";
pub const COLORS: [&str; 11] = [
    "",
    "--ink",
    "--ink-2",
    "--layer-red",
    "--layer-blue",
    "--layer-orange",
    "--layer-magenta",
    "--layer-ochre",
    "--layer-green",
    "--layer-violet",
    "--layer-cyan",
];

fn is_category(v: &str) -> bool {
    matches!(v, "wall" | "door" | "window" | "drafting" | "dimension") || PEN_CLASSES.contains(&v)
}
/// `RANK[by]` is truthy: the three scopes, and (as the JS table is a plain object) the names every object inherits.
fn rank_truthy(by: &str) -> bool {
    matches!(
        by,
        "element"
            | "type"
            | "category"
            | "constructor"
            | "__proto__"
            | "toString"
            | "valueOf"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toLocaleString"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
    )
}
fn rank(by: &str) -> u8 {
    match by {
        "element" => 3,
        "type" => 2,
        "category" => 1,
        _ => 0,
    }
}

/// `cleanOverride(o)`: an override as stored, made safe; None when it is not a usable one.
pub fn clean_override(o: Option<&J>) -> Option<J> {
    let o = o.filter(|x| matches!(x, J::Object(_) | J::Array(_)))?;
    let scope = get(o, "scope").filter(|s| truthy(Some(s)))?;
    let by = match get(scope, "by") {
        Some(J::String(s)) if rank_truthy(s) => s.clone(),
        _ => return None,
    };
    let value = match get(scope, "value") {
        Some(J::String(s)) if !s.is_empty() => s.clone(),
        _ => return None,
    };
    if by == "category" && !is_category(&value) {
        return None;
    }
    let wn = num(get(o, "weight"));
    let w = if wn > 0.0 { Some(js::max(0.5, js::min(8.0, wn))) } else { None };
    let dash = match get(o, "dash") {
        Some(J::String(s)) if DASHES.contains(&s.as_str()) => s.clone(),
        _ => "solid".to_string(),
    };
    let color = match get(o, "color") {
        Some(J::String(s)) if COLORS.contains(&s.as_str()) => s.clone(),
        _ => String::new(),
    };
    if w.is_none() && dash == "solid" && color.is_empty() {
        return None;
    }
    let id = if truthy(get(o, "id")) { sval(get(o, "id")) } else { String::new() };
    let mut sc = Map::new();
    sc.insert("by".into(), jstr(&by));
    sc.insert("value".into(), jstr(&js::slice16(&value, 80)));
    let mut m = Map::new();
    m.insert("id".into(), jstr(&id));
    m.insert("scope".into(), J::Object(sc));
    m.insert("weight".into(), w.map_or(J::Null, jnum));
    m.insert("dash".into(), jstr(&dash));
    m.insert("color".into(), jstr(&color));
    Some(J::Object(m))
}

/// An item a pen is looked up for.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub kind: Option<String>,
    pub cls: Option<String>,
    pub type_key: Option<String>,
    pub guid: Option<String>,
}

/// `penFor(overrides, item)` → { w, dash, color } or None. The more specific rule wins; the last one added wins within a rule.
pub fn pen_for(overrides: &[J], item: &Item) -> Option<J> {
    let mut best: Option<&J> = None;
    let mut rk = 0u8;
    for o in overrides {
        let sc = get(o, "scope");
        let by = match sc.and_then(|s| get(s, "by")) {
            Some(J::String(s)) => s.as_str(),
            _ => "",
        };
        let value = match sc.and_then(|s| get(s, "value")) {
            Some(J::String(s)) => s.as_str(),
            _ => continue,
        };
        let r = rank(by);
        let hit = (by == "category"
            && (item.kind.as_deref() == Some(value)
                || (item.cls.as_deref().is_some_and(|c| !c.is_empty())
                    && value.starts_with("Ifc")
                    && item.cls.as_deref().is_some_and(|c| c.to_lowercase().starts_with(&value.to_lowercase())))))
            || (by == "type" && item.type_key.as_deref() == Some(value))
            || (by == "element" && item.guid.as_deref() == Some(value));
        if hit && r >= rk {
            best = Some(o);
            rk = r;
        }
    }
    let b = best?;
    let w = if truthy(get(b, "weight")) { num(get(b, "weight")) } else { 0.0 };
    let mut m = Map::new();
    m.insert("w".into(), jnum(w));
    m.insert("dash".into(), get(b, "dash").cloned().unwrap_or(J::Null));
    m.insert("color".into(), get(b, "color").cloned().unwrap_or(J::Null));
    Some(J::Object(m))
}

fn same_val(a: &J, b: &J) -> bool {
    match (a, b) {
        (J::Number(x), J::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}
fn key_text(v: Option<&J>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(J::Null) => "null".to_string(),
        o => sval(o),
    }
}
fn opt_str(v: Option<&J>) -> Option<String> {
    match v {
        Some(J::String(s)) => Some(s.clone()),
        _ => None,
    }
}

/// `penColors(all, D, key)` → (viewer key, colour token). `all` = { <level GlobalId>: [override…] }, `d` = the model's data.
pub fn pen_colors(all: Option<&J>, d: Option<&J>, key: &dyn Fn(&J) -> J) -> Vec<(J, String)> {
    let mut out: Vec<(J, String)> = Vec::new();
    let levels: Vec<&J> = match d.and_then(|x| get(x, "levels")) {
        Some(J::Array(a)) => a.iter().collect(),
        _ => vec![],
    };
    let list_for = |storey: Option<&J>| -> Vec<J> {
        // the first level with that id (Map.set keeps the last one: later entries overwrite)
        let g =
            storey.and_then(|s| levels.iter().rev().find(|l| get(l, "id").is_some_and(|i| same_val(i, s))).and_then(|l| get(l, "guid")));
        let k = key_text(g);
        let l = match all.filter(|a| truthy(Some(a))).and_then(|a| get(a, &k)) {
            Some(J::Array(a)) => a.clone(),
            _ => vec![],
        };
        l.iter().filter_map(|o| clean_override(Some(o))).collect()
    };
    let mut put = |id: Option<&J>, color: Option<&J>| {
        let Some(c) = color.filter(|c| truthy(Some(c))) else { return };
        let k = key(id.unwrap_or(&J::Null));
        let text = sval(Some(c));
        match out.iter_mut().find(|e| same_val(&e.0, &k)) {
            Some(e) => e.1 = text,
            None => out.push((k, text)),
        }
    };
    if let Some(J::Array(ws)) = d.and_then(|x| get(x, "walls")) {
        for w in ws {
            let item = Item { kind: Some("wall".into()), type_key: opt_str(get(w, "typeKey")), guid: opt_str(get(w, "guid")), cls: None };
            let p = pen_for(&list_for(get(w, "storey")), &item);
            put(get(w, "id"), p.as_ref().and_then(|x| get(x, "color")));
        }
    }
    if let Some(J::Array(os)) = d.and_then(|x| get(x, "openings")) {
        for o in os {
            let kind = if matches!(get(o, "kind"), Some(J::String(s)) if s == "window") { "window" } else { "door" };
            let item = Item { kind: Some(kind.into()), type_key: opt_str(get(o, "typeKey")), guid: opt_str(get(o, "guid")), cls: None };
            let p = pen_for(&list_for(get(o, "storey")), &item);
            put(get(o, "id"), p.as_ref().and_then(|x| get(x, "color")));
        }
    }
    out
}

/// `isPenViewKey(k)`
pub fn is_pen_view_key(k: Option<&J>) -> bool {
    let s = if truthy(k) { sval(k) } else { String::new() };
    let digits = |r: &str| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit());
    for p in ["plan:", "rcp:", "section:"] {
        if let Some(r) = s.strip_prefix(p) {
            return r.chars().count() == 22 && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
        }
    }
    s.strip_prefix("callout:callout-").is_some_and(digits)
        || s.strip_prefix("drafting:drafting-").is_some_and(digits)
        || s.strip_prefix("elevation:").is_some_and(|r| matches!(r, "north" | "east" | "south" | "west"))
}

/// Context for [`effective_hand`].
pub struct HandCtx<'a> {
    /// view key → { hand, strength }
    pub hands: &'a Map<String, J>,
    pub callouts: &'a [J],
    pub templates: &'a [J],
    pub template_of: Option<&'a dyn Fn(&str) -> String>,
    pub alias: Option<&'a dyn Fn(&str) -> String>,
}

fn spread(base: &J, extra: Vec<(&str, J)>) -> J {
    let mut m = match base {
        J::Object(o) => o.clone(),
        _ => Map::new(),
    };
    for (k, v) in extra {
        m.insert(k.to_string(), v);
    }
    J::Object(m)
}

/// `effectiveHand(key, ctx, depth)`: the line style a view is drawn with, or None.
pub fn effective_hand(key: &str, ctx: &HandCtx<'_>, depth: u32) -> Option<J> {
    if key.is_empty() {
        return None;
    }
    let k = ctx.alias.map_or_else(|| key.to_string(), |f| f(key));
    // /^callout:(.+)$/ — `.` stops at a line terminator
    let id = k.strip_prefix("callout:").filter(|r| !r.is_empty() && !r.contains(['\n', '\r', '\u{2028}', '\u{2029}']));
    let co = id.and_then(|i| ctx.callouts.iter().find(|c| matches!(get(c, "id"), Some(J::String(s)) if s == i)));
    if let Some(co) = co {
        if let Some(own) = ctx.hands.get(&k).filter(|h| truthy(Some(h))) {
            return Some(spread(own, vec![("key", jstr(&k)), ("from", jstr("own"))]));
        }
        let up = match get(co, "parent") {
            Some(J::String(p)) if depth < 60 => effective_hand(p, ctx, depth + 1),
            _ => None,
        };
        return up.map(|u| {
            let from = if matches!(get(&u, "from"), Some(J::String(s)) if s == "template") { "template" } else { "parent" };
            spread(&u, vec![("from", jstr(from))])
        });
    }
    let name = ctx.template_of.map_or_else(String::new, |f| f(&k));
    let th = if name.is_empty() {
        None
    } else {
        ctx.templates
            .iter()
            .find(|t| matches!(get(t, "name"), Some(J::String(s)) if *s == name))
            .and_then(|t| get(t, "hand"))
            .filter(|h| truthy(Some(h)))
    };
    if let Some(th) = th {
        return Some(spread(th, vec![("key", jstr(&k)), ("from", jstr("template")), ("template", jstr(&name))]));
    }
    ctx.hands.get(&k).filter(|h| truthy(Some(h))).map(|own| spread(own, vec![("key", jstr(&k)), ("from", jstr("own"))]))
}
