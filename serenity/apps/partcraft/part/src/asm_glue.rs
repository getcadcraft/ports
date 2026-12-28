//! asm-glue.js (0.17.0) — the "glued" mark on a joint (0.16 MW.1766). A glued joint may name the glue and say something about it
//! (the setting time); both are free text.

use crate::js;
use crate::jv;
use serde_json::Value;

pub const GLUE_MAX: usize = 60;
pub const GLUE_NOTE_MAX: usize = 200;

/// `oneLine(s, max)`: runs of control characters become one space, trimmed, cut.
fn one_line(v: Option<&Value>, max: usize) -> String {
    let s = js::str_of(v);
    let mut out = String::new();
    let mut in_ctrl = false;
    for c in s.chars() {
        if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}') {
            if !in_ctrl {
                out.push(' ');
            }
            in_ctrl = true;
        } else {
            in_ctrl = false;
            out.push(c);
        }
    }
    js::slice16(js::trim(&out), max)
}

/// `setGlue(joint, { glued, glue, glueNote })`: set (or take off) the mark and its two texts on a joint; empty texts are not
/// kept. A missing option keeps what the joint has.
pub fn set_glue(joint: &mut Value, glued: Option<bool>, glue: Option<&Value>, glue_note: Option<&Value>) {
    let was = joint.get("glued").and_then(Value::as_bool) == Some(true);
    let (old_glue, old_note) = (joint.get("glue").cloned(), joint.get("glueNote").cloned());
    let glue_v = if glue.is_some() { glue.cloned() } else { old_glue };
    let note_v = if glue_note.is_some() { glue_note.cloned() } else { old_note };
    for k in ["glued", "glue", "glueNote"] {
        jv::del(joint, k);
    }
    if !glued.unwrap_or(was) {
        return;
    }
    jv::set(joint, "glued", true.into());
    let g = one_line(glue_v.as_ref(), GLUE_MAX);
    let n = one_line(note_v.as_ref(), GLUE_NOTE_MAX);
    if !g.is_empty() {
        jv::set(joint, "glue", g.into());
    }
    if !n.is_empty() {
        jv::set(joint, "glueNote", n.into());
    }
}

/// `usesGlue(asm)`.
pub fn uses_glue(asm: &Value) -> bool {
    jv::arr(asm.get("joints")).iter().any(|j| j.get("glued").and_then(Value::as_bool) == Some(true))
}
