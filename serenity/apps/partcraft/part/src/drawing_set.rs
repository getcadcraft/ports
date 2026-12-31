//! drawing-set.js (0.17 ORS4.42, 0.17.0): more than one drawing of a part or assembly, listed, renamed and deleted. The drawing on
//! screen stays in `owner.drawing`, so every drawing tool works on it as before; the others wait in
//! `owner.drawingSet = { at, list: [{ name, drawing? }] }`, where the entry at `at` is the one on screen (it holds only the name). An
//! owner with one drawing has no `drawingSet`.
//!
//! `readDrawingSet` is [`crate::asm_files17::read_drawing_set`]. The owner is a JSON object changed in place, as in the JS.

use crate::{js, jv};
use serde_json::Value;

pub const MAX_DRAWINGS: usize = 20;
const NAME_MAX: usize = 60;

/// `cleanName(s)`: `String(s ?? '')` with every run of white space one space, trimmed, at most 60 units.
pub fn clean_name(s: Option<&Value>) -> String {
    let raw = js::str_of(s);
    let mut out = String::new();
    let mut gap = false;
    for ch in raw.chars() {
        if js::is_ws(ch) {
            gap = true;
        } else {
            if gap {
                out.push(' ');
                gap = false;
            }
            out.push(ch);
        }
    }
    if gap {
        out.push(' ');
    }
    js::slice16(js::trim(&out), NAME_MAX)
}

fn list_of(owner: &Value) -> &[Value] {
    jv::arr(owner.get("drawingSet").and_then(|s| s.get("list")))
}
fn at_of(owner: &Value) -> Option<usize> {
    owner.get("drawingSet").and_then(|s| s.get("at")).and_then(Value::as_u64).and_then(|a| usize::try_from(a).ok())
}

/// `drawingList(owner, first)`: the names in order, the one on screen marked: `(name, current)`.
pub fn drawing_list(owner: &Value, first: &str) -> Vec<(Value, bool)> {
    if jv::truthy(owner.get("drawingSet")) {
        let at = at_of(owner);
        list_of(owner).iter().enumerate().map(|(i, e)| (e.get("name").cloned().unwrap_or(Value::Null), Some(i) == at)).collect()
    } else {
        vec![(Value::String(first.into()), true)]
    }
}

fn ensure(owner: &mut Value, first: &str) {
    if !jv::truthy(owner.get("drawingSet")) {
        jv::set(
            owner,
            "drawingSet",
            jv::obj(vec![("at", jv::unum(0)), ("list", Value::Array(vec![jv::obj(vec![("name", Value::String(first.into()))])]))]),
        );
    }
}

/// `freeName(owner, base)`: a name not in the list yet: `base 2`, `base 3` ...
pub fn free_name(owner: &Value, base: &str) -> String {
    let have: Vec<&Value> = list_of(owner).iter().filter_map(|e| e.get("name")).collect();
    let mut n = if list_of(owner).is_empty() { 2 } else { list_of(owner).len() + 1 };
    while have.iter().any(|h| h.as_str() == Some(&format!("{base} {n}"))) {
        n += 1;
    }
    format!("{base} {n}")
}

fn stash(owner: &mut Value) {
    let drawing = owner.get("drawing").cloned();
    let at = at_of(owner);
    if let (Some(at), Some(d)) = (at, drawing.filter(|d| jv::truthy(Some(d))))
        && let Some(e) =
            owner.get_mut("drawingSet").and_then(|s| s.get_mut("list")).and_then(Value::as_array_mut).and_then(|l| l.get_mut(at))
    {
        jv::set(e, "drawing", d);
    }
    jv::del(owner, "drawing");
}
fn take(owner: &mut Value, i: usize) {
    let mut moved = None;
    if let Some(s) = owner.get_mut("drawingSet") {
        jv::set(s, "at", jv::unum(i));
        if let Some(e) = s.get_mut("list").and_then(Value::as_array_mut).and_then(|l| l.get_mut(i)) {
            moved = e.get("drawing").filter(|d| jv::truthy(Some(d))).cloned();
            jv::del(e, "drawing");
        }
    }
    if let Some(d) = moved {
        jv::set(owner, "drawing", d);
    }
}

/// `addDrawing(owner, first, name, drawing)`: a new drawing at the end of the list, shown. False at the limit.
pub fn add_drawing(owner: &mut Value, first: &str, name: Option<&Value>, drawing: Value) -> bool {
    ensure(owner, first);
    if list_of(owner).len() >= MAX_DRAWINGS {
        return false;
    }
    stash(owner);
    let n = clean_name(name);
    let n = if n.is_empty() { free_name(owner, first) } else { n };
    if let Some(l) = owner.get_mut("drawingSet").and_then(|s| s.get_mut("list")).and_then(Value::as_array_mut) {
        l.push(jv::obj(vec![("name", Value::String(n))]));
        let last = l.len().saturating_sub(1);
        if let Some(s) = owner.get_mut("drawingSet") {
            jv::set(s, "at", jv::unum(last));
        }
    }
    jv::set(owner, "drawing", drawing);
    true
}

/// `openDrawing(owner, i)`: show drawing `i`. False when there is none, or it is the one shown.
pub fn open_drawing(owner: &mut Value, i: usize) -> bool {
    if !jv::truthy(owner.get("drawingSet")) || list_of(owner).get(i).is_none() || Some(i) == at_of(owner) {
        return false;
    }
    stash(owner);
    take(owner, i);
    true
}

/// `renameDrawing(owner, first, name)`: rename the drawing on screen. False for a name that is empty.
pub fn rename_drawing(owner: &mut Value, first: &str, name: Option<&Value>) -> bool {
    let n = clean_name(name);
    if n.is_empty() {
        return false;
    }
    ensure(owner, first);
    if let Some(at) = at_of(owner)
        && let Some(e) =
            owner.get_mut("drawingSet").and_then(|s| s.get_mut("list")).and_then(Value::as_array_mut).and_then(|l| l.get_mut(at))
    {
        jv::set(e, "name", Value::String(n));
    }
    true
}

/// `removeDrawing(owner)`: delete the drawing on screen; the one before it (or the next) is shown. The last one cannot be deleted.
pub fn remove_drawing(owner: &mut Value) -> bool {
    if !jv::truthy(owner.get("drawingSet")) || list_of(owner).len() < 2 {
        return false;
    }
    let at = at_of(owner).unwrap_or(0);
    jv::del(owner, "drawing");
    if let Some(l) = owner.get_mut("drawingSet").and_then(|s| s.get_mut("list")).and_then(Value::as_array_mut)
        && at < l.len()
    {
        l.remove(at);
    }
    take(owner, at.saturating_sub(1));
    true
}
