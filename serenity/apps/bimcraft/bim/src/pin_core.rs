//! pin-core.js — what the writer needs to know about a pin (0.12.2 FX.716): the property set `CadCraft_Pin`, the test
//! and the refusal. No imports of the model modules (model-write.js loads this one); the operations are in pin.js.
//! Ported: `PIN_PSET`, `pinKindOf`, `pinnedAmong`, `isPinned`, `pinGuard`, `pinWho`, `pinGuardProps`, `pinGuardGuid`, `pinRefused`,
//! `pinSkipped`, `takeSkipped`. An error the JavaScript throws with a `key` is a [`PinErr`] here; `From<PinErr> for JsErr` keeps the text
//! and [`pin_err_key`] tells which pin error a message was (the key the callers of the JavaScript test with `e.key`).

use cc_io_ifc::model::Id;

use crate::draw::tr;
use crate::draw::writer::W;
use crate::wapi::P;

pub const PIN_PSET: &str = "CadCraft_Pin";

fn is_true(v: &P) -> bool {
    match v {
        P::Bool(b) => *b,
        P::Str(s) => {
            let t = s.lossy().to_ascii_lowercase();
            t == "true" || matches!(t.as_str(), "t" | ".t" | "t." | ".t.")
        }
        _ => false,
    }
}

/// `pinKindOf(w, id)`: the word a person knows the element by: wall, door, window, floor, ... else "element".
pub fn pin_kind_of(w: &W<'_>, id: Id) -> &'static str {
    let class = w.api.line(id).ok().flatten().map(|l| l.class.to_ascii_lowercase()).unwrap_or_default();
    let map: [(&str, &str); 19] = [
        ("wall", "wall"),
        ("door", "door"),
        ("window", "window"),
        ("slab", "floor"),
        ("column", "column"),
        ("stair", "stair"),
        ("ramp", "ramp"),
        ("railing", "railing"),
        ("roof", "roof"),
        ("covering", "ceiling"),
        ("beam", "beam"),
        ("footing", "footing"),
        ("pile", "pile"),
        ("furnishing", "item"),
        ("member", "member"),
        ("annotation", "picture"),
        ("space", "room"),
        ("curtain", "curtain"),
        ("proxy", "item"),
    ];
    for (k, v) in map {
        if class.contains(k) {
            return v;
        }
    }
    "element"
}

/// `isPinned(w, id)`: the element's `CadCraft_Pin` set says `Pinned`.
pub fn is_pinned(w: &mut W<'_>, id: Id) -> bool {
    match w.read_pset(id, PIN_PSET) {
        Ok(Some(ps)) => ps.get("Pinned").is_some_and(is_true),
        _ => false,
    }
}

/// `pinnedAmong(w, list)`: those of the ids that are pinned.
pub fn pinned_among(w: &mut W<'_>, list: &[Id]) -> Vec<Id> {
    list.iter().copied().filter(|id| is_pinned(w, *id)).collect()
}

/// A refusal from the pin guard: the catalog key (`model.pin.err`, `model.pin.err.prop`) and its fills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinErr {
    pub key: String,
    pub fill: Vec<(String, String)>,
    pub msg: String,
}

impl PinErr {
    pub fn fill_of(&self, k: &str) -> Option<&str> {
        self.fill.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

/// `pinWho(w, id)`: "Floor W-12" (the kind and tag or name).
pub fn pin_who(w: &mut W<'_>, id: Id) -> String {
    let kind = tr::t(&format!("model.pin.kind.{}", pin_kind_of(w, id)), &[]);
    let nm = match w.line(id).ok().flatten() {
        Some(line) => {
            let tag = line.get("Tag");
            let base = match tag {
                Some(v) if !matches!(v, crate::wapi::JV::Null) => v,
                _ => line.a("Name"),
            };
            base.text_or_empty().trim().to_string()
        }
        None => String::new(),
    };
    if nm.is_empty() { kind } else { format!("{kind} {nm}") }
}

/// `pinGuard(w, id)`: throws when the element is pinned (`model.pin.err`, fill `{kind}`).
pub fn pin_guard(w: &mut W<'_>, id: Id) -> Result<(), PinErr> {
    if !is_pinned(w, id) {
        return Ok(());
    }
    let kind = tr::t(&format!("model.pin.kind.{}", pin_kind_of(w, id)), &[]);
    let msg = tr::t("model.pin.err", &[("kind", &kind)]);
    Err(PinErr { key: "model.pin.err".into(), fill: vec![("kind".into(), kind)], msg })
}

/// `pinRefused` of pin-core.js: the last refusal of a pinned element's property (the status line offers Unpin for it). `at` is the clock
/// of the JavaScript's `Date.now()`; this code has no clock of its own, so it stays 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PinRefused {
    pub guid: Option<String>,
    pub msg: String,
    pub who: String,
    pub at: u64,
}
thread_local! {
    static PIN_REFUSED: std::cell::RefCell<PinRefused> = std::cell::RefCell::new(PinRefused::default());
    static PIN_SKIPPED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static LAST_PIN: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}
/// The last `pinRefused` record.
pub fn pin_refused() -> PinRefused {
    PIN_REFUSED.with(|p| p.borrow().clone())
}
/// `pinSkipped.n = n`
pub fn set_pin_skipped(n: u32) {
    PIN_SKIPPED.with(|c| c.set(n));
}
/// `takeSkipped()`: how many pinned walls the last change left out, then zero
pub fn take_skipped() -> u32 {
    PIN_SKIPPED.with(|c| c.replace(0))
}
impl From<PinErr> for crate::api::JsErr {
    fn from(e: PinErr) -> crate::api::JsErr {
        LAST_PIN.with(|l| *l.borrow_mut() = Some((e.key.clone(), e.msg.clone())));
        crate::api::JsErr(e.msg)
    }
}
/// The `key` the pin error with this message carried (`model.pin.err` | `model.pin.err.prop`), when the message is the last one raised.
pub fn pin_err_key(e: &crate::api::JsErr) -> Option<String> {
    LAST_PIN.with(|l| l.borrow().as_ref().filter(|(_, m)| *m == e.0).map(|(k, _)| k.clone()))
}
/// `pinGuardProps(w, id, props)`: a pinned element also keeps its heights and its level: the refusal names the element and the
/// properties (`baseOffset`, `topLevel`, `topOffset`, `height`, `heightOffset`, `shape`) and is remembered in [`pin_refused`].
pub fn pin_guard_props(w: &mut W<'_>, id: Id, props: &[&str]) -> Result<(), PinErr> {
    if props.is_empty() || !is_pinned(w, id) {
        return Ok(());
    }
    let who = pin_who(w, id);
    let what = props.iter().map(|k| tr::t(&format!("model.pin.prop.{k}"), &[])).collect::<Vec<_>>().join(", ");
    let msg = tr::t("model.pin.err.prop", &[("who", &who), ("what", &what)]);
    let guid = w.guid_of(id).ok().flatten();
    PIN_REFUSED.with(|p| *p.borrow_mut() = PinRefused { guid, msg: msg.clone(), who: who.clone(), at: 0 });
    Err(PinErr { key: "model.pin.err.prop".into(), fill: vec![("who".into(), who), ("what".into(), what)], msg })
}
/// `pinGuardGuid(w, guid)`: `pinGuard` for a GlobalId (any product).
pub fn pin_guard_guid(w: &mut W<'_>, guid: &str) -> Result<(), PinErr> {
    if guid.is_empty() {
        return Ok(());
    }
    let mut found = w.by_guid(guid).ok().flatten();
    if found.is_none() {
        for id in w.api.ids("IFCPRODUCT", true) {
            if w.guid_of(id).ok().flatten().as_deref() == Some(guid) {
                found = Some(id);
                break;
            }
        }
    }
    match found {
        Some(id) => pin_guard(w, id),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_kinds_and_truth() {
        assert!(is_true(&P::Bool(true)));
        assert!(!is_true(&P::Bool(false)));
        assert!(is_true(&P::s("true")));
        assert!(is_true(&P::s(".T.")));
        assert!(!is_true(&P::s("1")));
        assert!(!is_true(&P::Undef));
    }
}
