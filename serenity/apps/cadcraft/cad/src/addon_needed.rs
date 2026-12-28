//! addon-needed.js (CadCraft 0.17.0, 0.14 SZ.7): a drawing that holds Electrical or P&ID content, opened where that add-on is not on.
//! Nothing is lost: Electrical devices are ordinary block references with attributes on EL- layers, P&ID objects are block references
//! whose xdata (CC_PID) passes through. What is missing is the add-on's own tools; this module only says so.
//!
//! [`addons_needed`] (the sets whose content the drawing has and whose add-on is off), [`needed_vars`] and [`needed_text`] (one
//! sentence for the command line / Problems; `needVars` and `libraryUrl` of addon-registry.js are here too).
//! Markers: Electrical = an insert of a block named EL_<IEC|ANSI>_<key>; P&ID = an object with xdata CC_PID.

use serde_json::Value;

use crate::doc::Doc;
use crate::entity::{Geo, Obj};

/// The sets the core knows by name (`SYMBOL_SETS`): key, add-on id, name.
pub const SYMBOL_SETS: [(&str, &str, &str); 2] = [("pid", "pid", "P&ID"), ("el", "electrical", "Electrical")];

/// A set the drawing has content of: the set key, its add-on's id and name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needed {
    pub set: &'static str,
    pub addon: &'static str,
    pub name: &'static str,
}

/// `/^EL_(IEC|ANSI)_/`
fn is_el_block(b: &str) -> bool {
    b.strip_prefix("EL_").is_some_and(|r| r.starts_with("IEC_") || r.starts_with("ANSI_"))
}

/// `addonsNeeded(doc, isOn)`.
pub fn addons_needed(doc: &Doc, is_on: &dyn Fn(&str) -> bool) -> Vec<Needed> {
    let want: Vec<&(&str, &str, &str)> = SYMBOL_SETS.iter().filter(|(k, _, _)| !is_on(k)).collect();
    if want.is_empty() {
        return Vec::new();
    }
    let (mut el, mut pid) = (false, false);
    let wants = |k: &str| want.iter().any(|(w, _, _)| *w == k);
    let mut scan = |it: &mut dyn Iterator<Item = &crate::entity::Entity>| {
        for e in it {
            let Geo::Insert(i) = &e.geo else { continue };
            if wants("el") && is_el_block(&i.block) {
                el = true;
            }
            if wants("pid") && e.extra.get("xd").and_then(Value::as_object).is_some_and(|x| x.contains_key("CC_PID")) {
                pid = true;
            }
        }
    };
    scan(&mut doc.model());
    for l in &doc.layouts {
        scan(&mut doc.space_entities(l.space));
    }
    want.iter()
        .filter(|(k, _, _)| (*k == "el" && el) || (*k == "pid" && pid))
        .map(|(k, a, n)| Needed { set: k, addon: a, name: n })
        .collect()
}

/// `libraryUrl(addonId)`: the add-on's page in the Library.
pub fn library_url(addon_id: &str) -> String {
    format!("https://getcadcraft.com/library/addons/{}", crate::js::encode_uri_component(addon_id))
}

/// `neededVars(list)` = `needVars(keys)`: the variables of the "add-on needed" sentences (names, what, What, are, it, link).
pub fn needed_vars(list: &[Needed]) -> Obj {
    let sets: Vec<&(&str, &str, &str)> = list.iter().filter_map(|x| SYMBOL_SETS.iter().find(|(k, _, _)| *k == x.set)).collect();
    let names = sets.iter().map(|s| s.2).collect::<Vec<_>>().join(" and ");
    let many = sets.len() > 1;
    let what = format!("the {names}{}", if many { " add-ons" } else { " add-on" });
    let mut cap = String::from("T");
    cap.push_str(&what.chars().skip(1).collect::<String>());
    let mut o = Obj::new();
    o.insert("names".into(), names.into());
    o.insert("what".into(), what.into());
    o.insert("What".into(), cap.into());
    o.insert("are".into(), (if many { "are" } else { "is" }).into());
    o.insert("it".into(), (if many { "them" } else { "it" }).into());
    o.insert("link".into(), sets.iter().map(|s| library_url(s.1)).collect::<Vec<_>>().join(" ").into());
    o
}

const EN: &str = "This drawing has {names} content. It is kept as it is and drawn as ordinary objects. To edit it with that content's own tools, you need {what}. Add {it} from the Library: {link}";

/// `neededText(t, list)`: one sentence for the command line / Problems. `t(key, vars)` is the language catalog's lookup; a key it does not
/// know comes back as itself, and the English wording stands in.
pub fn needed_text(t: &dyn Fn(&str, &Obj) -> String, list: &[Needed]) -> String {
    let vars = needed_vars(list);
    let r = t("addons.needed.drawing", &vars);
    if !r.is_empty() && r != "addons.needed.drawing" {
        return r;
    }
    let mut out = String::new();
    let mut rest = EN;
    while let Some(i) = rest.find('{') {
        out.push_str(rest.get(..i).unwrap_or(""));
        let tail = rest.get(i + 1..).unwrap_or("");
        match tail.find('}') {
            Some(j) if tail.get(..j).is_some_and(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) => {
                let k = tail.get(..j).unwrap_or("");
                match vars.get(k) {
                    Some(Value::String(v)) => out.push_str(v),
                    _ => out.push_str("undefined"),
                }
                rest = tail.get(j + 1..).unwrap_or("");
            }
            _ => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}
