//! KINDLAYER (dims-ors-cmd.js, CadCraft 0.14.0 MW.71): the layer new objects of each kind go on, from the command line.
//! The table and its rules are `cc_cad::kindlayers`; a change is one undo step and counts as a change of the drawing.

use cc_cad::kindlayers::{KINDS, set_kind_table};
use cc_cad::{Obj, js};
use serde_json::Value;

use crate::engine::{Ctx, Opts, R, Reply, doc_err};
use crate::input::Def;

/// KINDLAYER (alias LAYERBYKIND): list the table, ask for a kind, then for its layer (empty: the current layer).
pub async fn kindlayer(c: Ctx) -> R {
    let table: Obj = c.doc().meta.get("kindLayers").and_then(Value::as_object).cloned().unwrap_or_default();
    let layer_of = |k: &str| table.get(k).and_then(|e| e.get("layer")).and_then(Value::as_str).map(str::to_string);
    let kind_name = |k: &str| c.t(&format!("kindlayers.kind.{k}"));
    for k in KINDS {
        let layer = layer_of(k).unwrap_or_else(|| c.t("kindlayers.current"));
        c.print(&c.tv("kindlayers.line", &[("kind", kind_name(k)), ("layer", layer)]));
    }
    // the option of a kind is its name with the first two letters as the letters to type (DImension, CEntermark)
    let options = KINDS
        .iter()
        .map(|k| {
            let key: String = k.chars().enumerate().map(|(i, ch)| if i < 2 { ch.to_ascii_uppercase() } else { ch }).collect();
            c.opt(&key, &kind_name(k))
        })
        .collect();
    let Reply::Opt(key) = c.keyword(c.t("kindlayers.ask.kind"), Opts { options, none: true, ..Opts::default() }).await? else {
        return Ok(());
    };
    let Some(kind) = KINDS.iter().find(|k| k.eq_ignore_ascii_case(&key)).copied() else { return Ok(()) };
    let had = layer_of(kind).unwrap_or_default();
    let default = (!had.is_empty()).then(|| Def::Str(had.clone()));
    let typed = match c.string(c.t("kindlayers.ask.layer"), Opts { default, ..Opts::default() }).await? {
        Reply::Str(s) => s,
        _ => String::new(),
    };
    // 0.14.0's command line: Enter on a text prompt that shows a default takes that default
    let name = js::trim(if typed.is_empty() { &had } else { &typed }).to_string();
    let not_printed = table.get(kind).and_then(|e| e.get("plot")) == Some(&Value::Bool(false));
    let set = |name: &str, not_printed: bool| set_kind_table(&mut c.sh().doc.borrow_mut(), kind, name, not_printed).map_err(doc_err);
    if !name.is_empty() && !set(&name, not_printed)? {
        c.print(&c.t("kindlayers.bad"));
        return Ok(());
    }
    if name.is_empty() {
        set("", false)?;
    }
    let layer = if name.is_empty() { c.t("kindlayers.current") } else { name };
    c.print(&c.tv("kindlayers.set", &[("kind", kind_name(kind)), ("layer", layer)]));
    Ok(())
}
