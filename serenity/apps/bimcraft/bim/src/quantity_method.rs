//! quantity-method.js (BimCraft 0.17.0): the project's measurement method, kept in the IFC (booklet row BK.42). A thin adapter over
//! qty_methods.rs (quantities/methods.js). Stored on the IfcProject as the property set CadCraft_Quantities: Format
//! `cadcraft-quantities 1`, Method (the method's id), MethodName, MethodFile (the whole pack as JSON when it is an office's own file,
//! '' for a shipped pack). No set = the CadCraft default.

use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::writer::{W, row};
use crate::qty_methods::{DEFAULT_METHOD, builtin_methods, clean_method, default_method, find_method, is_default, method_rule};
use crate::wapi::P;

pub const METHOD_PSET: &str = "CadCraft_Quantities";
/// `MM`: the units BimCraft measures in, for methodRule (m2 = 1e6 mm², mm = 1)
pub const MM_M2: f64 = 1e6;
pub const MM_MM: f64 = 1.0;

/// What `readMethodSetting` gives back.
#[derive(Clone, Debug, PartialEq)]
pub struct MethodSetting {
    pub id: String,
    pub method: J,
    /// the office pack
    pub own: Option<J>,
    /// the id is not known here: the default is used
    pub missing: bool,
}
fn project_of(w: &W<'_>) -> Option<cc_io_ifc::model::Id> {
    w.ids("IFCPROJECT").first().copied()
}
/// `readMethodSetting(w)`
pub fn read_method_setting(w: Option<&mut W<'_>>) -> MethodSetting {
    let none = MethodSetting { id: DEFAULT_METHOD.to_string(), method: default_method(), own: None, missing: false };
    let Some(w) = w else { return none };
    let Some(p) = project_of(w) else { return none };
    let ps = w.read_pset(p, METHOD_PSET).unwrap_or(None);
    let id = match ps.as_ref().and_then(|m| m.get("Method")) {
        Some(P::Str(s)) => crate::js::trim(&s.lossy()).to_string(),
        _ => String::new(),
    };
    if id.is_empty() || id == DEFAULT_METHOD {
        return none;
    }
    let mut own = None;
    if let Some(P::Str(f)) = ps.as_ref().and_then(|m| m.get("MethodFile"))
        && !crate::js::trim(&f.lossy()).is_empty()
        && let Ok(doc) = serde_json::from_str::<J>(&f.lossy())
    {
        let r = clean_method(&doc);
        if let Some(m) = r.get("method").filter(|m| m.is_object())
            && m.get("id").and_then(J::as_str) == Some(id.as_str())
            && !builtin_methods().iter().any(|b| b.get("id").and_then(J::as_str) == Some(id.as_str()))
        {
            own = Some(m.clone());
        }
    }
    let list = own.clone().map(|m| json!([m]));
    let method = find_method(&id, list.as_ref());
    if method.is_object() {
        MethodSetting { id, method, own, missing: false }
    } else {
        MethodSetting { id, method: default_method(), own: None, missing: true }
    }
}
/// `activeMethod(w)`: the method in force (never null)
pub fn active_method(w: &mut W<'_>) -> J {
    read_method_setting(Some(w)).method
}
/// `ruleOf(w, quantity)`: the rule of one quantity in BimCraft's units, or None under the default method (callers then measure exactly as before)
pub fn rule_of(w: &mut W<'_>, quantity: &str) -> Option<J> {
    let m = active_method(w);
    if is_default(&m) { None } else { Some(method_rule(&m, quantity, MM_M2, MM_MM)) }
}
/// `writeMethodSetting(w, id, own)` inside an op; own: a cleaned office pack → the method
pub fn write_method_setting(w: &mut W<'_>, id: &str, own: Option<&J>) -> R<J> {
    let Some(p) = project_of(w) else { return Err(JsErr("no project".into())) };
    let list = own.map(|m| json!([m]));
    let method = find_method(id, list.as_ref());
    if !method.is_object() {
        return Err(JsErr("unknown method".into()));
    }
    let is_own = own.is_some_and(|o| o.get("id").and_then(J::as_str) == Some(id))
        && !builtin_methods().iter().any(|m| m.get("id").and_then(J::as_str) == Some(id));
    if id == DEFAULT_METHOD && w.read_pset(p, METHOD_PSET)?.is_none() {
        return Ok(method);
    }
    let name = method.get("name").and_then(J::as_str).unwrap_or_default().to_string();
    let file = if is_own { serde_json::to_string(own.unwrap_or(&J::Null)).unwrap_or_default() } else { String::new() };
    w.upsert_pset(
        p,
        METHOD_PSET,
        &[
            row("Format", "IFCLABEL", P::s("cadcraft-quantities 1")),
            row("Method", "IFCIDENTIFIER", P::s(id)),
            row("MethodName", "IFCLABEL", P::s(&name)),
            row("MethodFile", "IFCTEXT", P::s(&file)),
        ],
    )?;
    Ok(method)
}
