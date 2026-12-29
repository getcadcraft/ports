//! doc.js `visible`'s annotative clause (ORS.26): `!(e.ann && annoHidden(this, e))`, and anno-scale-cad.js's page-wide flag
//! `annoMulti` (set once a drawing has used scale lists or switched "show all" off; `annoHook`). cc-cad cannot see the scale
//! lists (cc-cad-geom), so the engine installs [`hidden`] as `Doc::visible`'s hook ([`install`]) and keeps the flag here.

use cc_cad::doc::{Doc, EntOp};
use cc_cad::entity::Entity;
use cc_cad_geom::anno_scale_lists::{AnnoMulti, anno_hidden};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

static MULTI: AtomicBool = AtomicBool::new(false);

/// `noteAnnoMulti()`
pub fn note_anno_multi() {
    MULTI.store(true, Ordering::Relaxed);
}

/// Is the flag set?
pub fn anno_multi_on() -> bool {
    MULTI.load(Ordering::Relaxed)
}

/// `annoHidden(doc, e)` with the page-wide flag.
pub fn hidden(doc: &Doc, e: &Entity) -> bool {
    anno_hidden(doc, &AnnoMulti { on: anno_multi_on() }, e)
}

/// `annoHook(ops)` (a `Doc.editHooks` pass): an object given a scale list, or "show all" switched off, sets the flag.
fn hook(doc: &mut Doc, ops: &[EntOp]) -> Result<(), cc_cad::doc::DocError> {
    if anno_multi_on() {
        return Ok(());
    }
    if doc.meta.get("annoAll") == Some(&Value::Bool(false)) {
        note_anno_multi();
        return Ok(());
    }
    for op in ops {
        if op.after.as_ref().is_some_and(|a| a.extra.get("asl").is_some_and(Value::is_array)) {
            note_anno_multi();
            break;
        }
    }
    Ok(())
}

/// Put the clause into `Doc::visible` and the flag's hook on `Doc::change`.
pub fn install() {
    cc_cad::doc::install_visible_hook(hidden);
    cc_cad::doc::install_op_hook(hook);
}
