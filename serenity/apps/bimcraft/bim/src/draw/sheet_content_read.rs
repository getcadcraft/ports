//! sheet-content-read.js, the small rules a sheet check stands on: whether a view hides a class, whether a view reference is a callout
//! and what an opening is called in the check's list. The facts of a plan, an elevation and a model (`planFacts`, `elevFacts`,
//! `modelFacts`, `sheetFacts`) and the fixes (`fixOp`, `tagAllFix`) stand on the views, marks, annotations and dimensions modules of the
//! web app that this crate does not hold as one (see the ledger).

use crate::draw::openings::{opening_type, opening_type_name};
use crate::draw::tr::t;

/// `isCallout(ref)`: `callout-<digits>`
pub fn is_callout(r: &str) -> bool {
    r.strip_prefix("callout-").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}
/// `hidesClass(eff, cls)`: a class the view hides, whatever its letter case
pub fn hides_class(hidden: &[String], cls: &str) -> bool {
    let c = crate::js::lower(cls);
    hidden.iter().any(|h| crate::js::lower(h) == c)
}
/// `openingLabel(o)`: its mark, else its name, else its type's name, else "door" or "window"
pub fn opening_label(mark: &str, name: &str, type_key: &str, kind: &str) -> String {
    if !mark.is_empty() {
        return mark.to_string();
    }
    if !name.is_empty() {
        return name.to_string();
    }
    match opening_type(type_key) {
        Some(ty) => opening_type_name(&ty),
        None => t(if kind == "door" { "shs.check.door" } else { "shs.check.window" }, &[]),
    }
}
