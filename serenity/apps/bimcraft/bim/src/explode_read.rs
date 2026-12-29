//! explode-trade.js `readTrades` (BimCraft 0.17.0): the trade of every element of a model, from its class, its system, its type object, the
//! slab's load bearing property, the assemblies it belongs to and the ports it is connected through. The model is read through
//! [`TradeModel`] (the lines of the relations and the objects they point to, as JSON, and the names of the line types); the reading of a
//! STEP file into those lines is the IFC reader's, not here.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::{HashMap, HashSet};

use serde_json::Value as J;

use crate::explode_trade::{camel_classes, fixed_has, general_has, slabs_has, system_trade, trade_of};
use crate::js::OMap;
use crate::jsv::{get, jstr, sval};

/// What `readTrades` asks of the model: `GetLineIDsWithType`, `GetLine` and the type name of a line (`GetNameFromTypeCode(GetLineType())`).
#[derive(Default, Debug)]
pub struct TradeModel {
    /// `GetLine(id)`, a line as JSON: handles are `{ "value": id }` (or the bare id), lists are arrays.
    pub lines: HashMap<i64, J>,
    /// the type name of a line, as the reader gives it (upper or camel case).
    pub type_names: HashMap<i64, String>,
    /// `GetLineIDsWithType(type)`, by the type's name in upper case.
    pub by_type: HashMap<String, Vec<i64>>,
    /// relation classes the schema does not have (the JS constant is undefined).
    pub no_class: HashSet<String>,
}
impl TradeModel {
    fn each(&self, ty: &str, mut f: impl FnMut(&J, i64)) {
        if self.no_class.contains(ty) {
            return;
        }
        for &id in self.by_type.get(ty).map_or(&[][..], Vec::as_slice) {
            if let Some(r) = self.lines.get(&id).filter(|r| !r.is_null()) {
                f(r, id);
            }
        }
    }
    fn name(&self, id: Option<i64>) -> String {
        id.and_then(|i| self.type_names.get(&i)).cloned().unwrap_or_default()
    }
}

/// `ref(x)`: the value of a handle, or the value itself, as an id.
fn refid(x: Option<&J>) -> Option<i64> {
    let v = match x {
        Some(J::Object(o)) => o.get("value"),
        other => other,
    };
    match v {
        Some(J::Number(n)) => n.as_f64().map(|f| f as i64),
        _ => None,
    }
}
fn ref_val(x: Option<&J>) -> Option<&J> {
    match x {
        Some(J::Object(o)) => o.get("value"),
        other => other,
    }
}
/// `txt(x)`: `String(ref(x) ?? '')` without a leading and a trailing dot.
fn txt(x: Option<&J>) -> String {
    let s = sval(ref_val(x));
    let s = s.strip_prefix('.').unwrap_or(&s);
    s.strip_suffix('.').unwrap_or(s).to_string()
}
fn list(r: &J, k: &str) -> Vec<J> {
    match get(r, k) {
        Some(J::Array(a)) => a.clone(),
        _ => vec![],
    }
}
fn lower_is(s: &str, alts: &[&str]) -> bool {
    let l = s.to_lowercase();
    alts.iter().any(|a| l == format!("ifc{a}"))
}

/// `readTrades(api, WebIFC, modelID, classOf, keyBase, roofIds)`: `(key, trade)` for every element but the spaces, keys are `key_base + id`, in
/// the order of `class_of`.
pub fn read_trades(m: &TradeModel, class_of: &[(i64, String)], key_base: i64, roof_ids: Option<&HashSet<i64>>) -> Vec<(i64, String)> {
    let cls_of: HashMap<i64, &String> = class_of.iter().map(|(i, c)| (*i, c)).collect();
    let mut sys_text: OMap<Option<i64>, Option<&'static str>> = OMap::new();
    let mut system: OMap<Option<i64>, &'static str> = OMap::new();
    let mut text_of_group = |gid: Option<i64>, sys_text: &mut OMap<Option<i64>, Option<&'static str>>| -> Option<&'static str> {
        if !sys_text.has(&gid) {
            let mut t = None;
            let n = m.name(gid);
            if lower_is(&n, &["distributionsystem", "distributioncircuit", "system", "electricalcircuit", "buildingsystem"]) {
                if let Some(g) = gid.and_then(|g| m.lines.get(&g)).filter(|g| !g.is_null()) {
                    let tx = |k: &str| -> Option<&'static str> {
                        let s = txt(get(g, k));
                        system_trade(Some(&jstr(&s)))
                    };
                    t = tx("PredefinedType")
                        .or_else(|| tx("ObjectType"))
                        .or_else(|| tx("Name"))
                        .or_else(|| tx("LongName"))
                        .or_else(|| if n.to_lowercase().contains("electricalcircuit") { Some("elec") } else { None });
                }
            }
            sys_text.set(gid, t);
        }
        sys_text.get(&gid).copied().flatten()
    };
    m.each("IFCRELASSIGNSTOGROUP", |r, _| {
        if let Some(t) = text_of_group(refid(get(r, "RelatingGroup")), &mut sys_text) {
            for h in list(r, "RelatedObjects") {
                system.set(refid(Some(&h)), t);
            }
        }
    });
    let mut type_cls: OMap<i64, String> = OMap::new();
    m.each("IFCRELDEFINESBYTYPE", |r, _| {
        let mut c = String::new();
        for h in list(r, "RelatedObjects") {
            let Some(id) = refid(Some(&h)) else { continue };
            if !cls_of.get(&id).is_some_and(|c| general_has(c)) {
                continue;
            }
            if c.is_empty() {
                let n = m.name(refid(get(r, "RelatingType")));
                c = if n.to_lowercase().ends_with("type") { n[..n.len() - 4].to_string() } else { n };
            }
            type_cls.set(id, c.clone());
        }
    });
    let camel: HashMap<String, String> = camel_classes().into_iter().map(|c| (c.to_uppercase(), c)).collect();
    for i in 0..type_cls.keys.len() {
        let c = type_cls.vals[i].clone();
        type_cls.vals[i] = camel.get(&c.to_uppercase()).cloned().unwrap_or(c);
    }
    // slabs: load bearing, foundation
    let mut slabs: OMap<i64, (String, bool)> = OMap::new();
    for (id, c) in class_of {
        if slabs_has(c) {
            let p = m.lines.get(id).map_or(String::new(), |l| txt(get(l, "PredefinedType")));
            slabs.set(*id, (p, false));
        }
    }
    if !slabs.is_empty() {
        m.each("IFCRELDEFINESBYPROPERTIES", |r, _| {
            let objs: Vec<i64> = list(r, "RelatedObjects").iter().filter_map(|h| refid(Some(h))).filter(|id| slabs.has(id)).collect();
            if objs.is_empty() {
                return;
            }
            let Some(d) = refid(get(r, "RelatingPropertyDefinition")).and_then(|i| m.lines.get(&i)) else { return };
            for h in list(d, "HasProperties") {
                let Some(p) = refid(Some(&h)).and_then(|i| m.lines.get(&i)) else { continue };
                if txt(get(p, "Name")) != "LoadBearing" {
                    continue;
                }
                let v = ref_val(get(p, "NominalValue"));
                if matches!(v, Some(J::Bool(true))) || matches!(v, Some(J::String(s)) if s == "T" || s == ".T.") {
                    for id in &objs {
                        if let Some(s) = slabs.get_mut(id) {
                            s.1 = true;
                        }
                    }
                }
            }
        });
    }
    // assemblies: a part takes the trade of a curtain wall, stair, ramp, railing, roof or framed assembly it belongs to
    let mut whole: OMap<Option<i64>, &'static str> = OMap::new();
    let mut parts: HashMap<Option<i64>, Vec<Option<i64>>> = HashMap::new();
    m.each("IFCRELAGGREGATES", |r, _| {
        let w = refid(get(r, "RelatingObject"));
        let c: Option<String> = w
            .and_then(|w| cls_of.get(&w).map(|c| (*c).clone()))
            .filter(|c| !c.is_empty())
            .or_else(|| camel.get(&m.name(w).to_uppercase()).cloned());
        let t = match c.as_deref() {
            Some("IfcElementAssembly") => Some("struct"),
            Some(c) if fixed_has("arch", c) => Some("arch"),
            _ => None,
        };
        if let Some(t) = t {
            parts.entry(w).or_default().extend(list(r, "RelatedObjects").iter().map(|h| refid(Some(h))));
            whole.set(w, t);
        }
    });
    let mut parent: OMap<Option<i64>, &'static str> = OMap::new();
    fn give(
        parts: &HashMap<Option<i64>, Vec<Option<i64>>>,
        parent: &mut OMap<Option<i64>, &'static str>,
        w: Option<i64>,
        t: &'static str,
        depth: u32,
    ) {
        for p in parts.get(&w).map_or(&[][..], Vec::as_slice) {
            if !parent.has(p) && depth < 6 {
                parent.set(*p, t);
                give(parts, parent, *p, t, depth + 1);
            }
        }
    }
    for i in 0..whole.keys.len() {
        give(&parts, &mut parent, whole.keys[i], whole.vals[i], 0);
    }
    // ports: who is connected to whom
    let mut owner: OMap<Option<i64>, Option<i64>> = OMap::new();
    let mut near: OMap<i64, Vec<i64>> = OMap::new();
    m.each("IFCRELCONNECTSPORTTOELEMENT", |r, _| owner.set(refid(get(r, "RelatingPort")), refid(get(r, "RelatedElement"))));
    m.each("IFCRELNESTS", |r, _| {
        for h in list(r, "RelatedObjects") {
            if m.name(refid(Some(&h))).to_lowercase() == "ifcdistributionport" {
                owner.set(refid(Some(&h)), refid(get(r, "RelatingObject")));
            }
        }
    });
    m.each("IFCRELCONNECTSPORTS", |r, _| {
        let a = owner.get(&refid(get(r, "RelatingPort"))).copied().flatten();
        let b = owner.get(&refid(get(r, "RelatedPort"))).copied().flatten();
        if let (Some(a), Some(b)) = (a, b) {
            if a != b {
                match near.get_mut(&a) {
                    Some(v) => v.push(b),
                    None => near.set(a, vec![b]),
                }
                match near.get_mut(&b) {
                    Some(v) => v.push(a),
                    None => near.set(b, vec![a]),
                }
            }
        }
    });
    // a port's own system speaks for its element
    for i in 0..owner.keys.len() {
        let (port, el) = (owner.keys[i], owner.vals[i]);
        if !system.has(&el) && system.has(&port) {
            if let Some(t) = system.get(&port).copied() {
                system.set(el, t);
            }
        }
    }
    // through the ports, nearest first: what has no system takes the trade of what it is connected to
    let mut connected: OMap<i64, &'static str> = OMap::new();
    let mut queue: Vec<(i64, &'static str)> = vec![];
    for id in near.keys.clone() {
        let cls = cls_of.get(&id).map(|c| c.as_str()).unwrap_or("");
        let own = system.get(&Some(id)).copied().or(if fixed_has("hvac", cls) {
            Some("hvac")
        } else if fixed_has("elec", cls) {
            Some("elec")
        } else if cls == "IfcSanitaryTerminal" {
            Some("plumb")
        } else {
            None
        });
        if let Some(o) = own {
            queue.push((id, o));
        }
    }
    let mut i = 0;
    while i < queue.len() {
        let (id, t) = queue[i];
        i += 1;
        for n in near.get(&id).cloned().unwrap_or_default() {
            if !system.has(&Some(n)) && !connected.has(&n) {
                connected.set(n, t);
                queue.push((n, t));
            }
        }
    }
    let mut out = vec![];
    for (id, cls) in class_of {
        if cls == "IfcSpace" {
            continue;
        }
        let mut el = serde_json::Map::new();
        el.insert("cls".into(), jstr(cls));
        if let Some(t) = type_cls.get(id) {
            el.insert("typeCls".into(), jstr(t));
        }
        if let Some((p, lb)) = slabs.get(id) {
            el.insert("predefined".into(), jstr(p));
            el.insert("loadBearing".into(), J::Bool(*lb));
        }
        if let Some(r) = roof_ids {
            el.insert("roof".into(), J::Bool(r.contains(id)));
        }
        if let Some(t) = system.get(&Some(*id)) {
            el.insert("system".into(), jstr(t));
        }
        if let Some(t) = connected.get(id) {
            el.insert("connected".into(), jstr(t));
        }
        if let Some(t) = parent.get(&Some(*id)) {
            el.insert("parent".into(), jstr(t));
        }
        let t = trade_of(&J::Object(el));
        out.push((key_base + id, t.as_str().map_or_else(String::new, str::to_string)));
    }
    out
}
