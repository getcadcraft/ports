//! SELECTIONSET, -SELECTIONSET and -QSELECT (`selsets-cmd.js`, CadCraft 0.14.0, MW.190), and Quick select at any
//! "Select objects" prompt (`selsets-prompt.js`), over [`cc_cad::selsets`] (the saved filters and the sets) and
//! [`crate::cmd::qselect`] (running a rule).
//!
//! ```text
//! -QSELECT                     run a saved Quick select filter by name (? lists them)
//! SELECTIONSET (NAMEDSEL)      the Selection sets panel when the host has one, else the command line
//! -SELECTIONSET                Save, SElect, Add, Remove, AddTo, RemoveFrom, ReVeal, REName, Delete, ?
//! Q at "Select objects"        a saved filter by name: its matches join (or, removing, leave) what is being collected
//! ```
//!
//! [`set_action`] is what a panel's buttons and the command line both do.
//!
//! Left out, with what each waits for:
//! - **Hide, SHow, Isolate, End** stand on the reference's `objhide.js` (objects hidden for the session, 0.12.1's
//!   ORS.5), which this tree does not have; the prompt does not offer them. ReVeal is here: it counts the members on
//!   layers that are off, frozen or locked and hands them to [`crate::Host::reveal_objects`].
//! - At "Select objects" the reference opens the Quick select dialog when the host has one and takes the rule it gives
//!   back; this tree's host only opens the dialog for QSELECT itself, so `Q` always asks for a saved filter by name.
//!
//! As in the reference, `-QS` and `-NAMEDSEL` reach QSELECT and SELECTIONSET: a typed name loses its leading `-`
//! before the aliases are tried, so an alias that starts with one is never found.

use std::collections::HashSet;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad::js;
use cc_cad::selsets as model;

use crate::cmd::qselect::{QsVal, Spec, quick_select};
use crate::engine::{Ctx, IdSet, Opts, R, Reply};
use crate::input::Def;

/// The answer a prompt gave as text.
fn answer(r: &Reply) -> String {
    match r {
        Reply::Opt(k) | Reply::Str(k) => k.clone(),
        _ => String::new(),
    }
}

/// A typed name, trimmed (`(await c.string(…)).trim()`).
async fn ask_name(c: &Ctx, key: &str) -> R<String> {
    Ok(js::trim(&answer(&c.string(c.t(key), Opts::default()).await?)).to_string())
}

fn editable_pool(doc: &Doc) -> Vec<&Entity> {
    doc.entities().filter(|e| doc.editable(e)).collect()
}

/// `filterSpec(filter, current)`: the saved filter as Quick select's rule; one saved for "the selection" looks only
/// inside `current`.
pub fn filter_spec(f: &model::Filter, current: &[u64]) -> Spec {
    Spec {
        typ: f.typ.clone(),
        prop: f.prop.clone(),
        op: f.op.clone(),
        value: match &f.value {
            model::FilterValue::Null => QsVal::Null,
            model::FilterValue::Num(n) => QsVal::Num(*n),
            model::FilterValue::Str(s) => QsVal::Str(s.clone()),
        },
        exclude: f.exclude,
        within: f.apply_sel.then(|| current.to_vec()),
        append: false,
    }
}

/// `runFilter(doc, filter, current)` → the ids, of the open space's objects that can be selected, the filter matches.
pub fn run_filter(doc: &Doc, f: &model::Filter, current: &[u64]) -> Vec<u64> {
    quick_select(&editable_pool(doc), &filter_spec(f, current))
}

/// One action on a set (`setAction`'s `kind`). The reference's `hide`, `show`, `isolate` and `end` are not here (see
/// the module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetAction {
    /// the selection becomes the set's members that can be selected
    Select,
    /// they join the selection
    Add,
    /// the set's members leave the selection
    Remove,
    /// the selected objects join the set itself
    AddTo,
    /// the selected objects leave the set itself
    RemoveFrom,
    /// count, and show, the members that cannot be seen or picked
    Reveal,
    /// the set goes; its objects stay
    Delete,
}

/// `setAction({ doc, host, print }, kind, name, only)`: one action on the set called `name`; `only` stands in for
/// the selection (AddTo, RemoveFrom). A change to the drawing is one undo step.
pub fn set_action(c: &Ctx, kind: SetAction, name: &str, only: Option<&[u64]>) -> R {
    let Some(s) = model::find_set(&c.doc(), name) else {
        c.print(&c.tv("selsets.set.unknown", &[("name", name.to_string())]));
        return Ok(());
    };
    let named = |n: usize| [("name", s.name.clone()), ("n", n.to_string())];
    match kind {
        SetAction::AddTo | SetAction::RemoveFrom => {
            let ids: Vec<u64> = {
                let given = only.map_or_else(|| c.sh().host.borrow().selection(), <[u64]>::to_vec);
                let d = c.doc();
                given.into_iter().filter(|id| d.get(*id).is_some()).collect()
            };
            if ids.is_empty() {
                c.print(&c.t("selsets.set.nothing_selected"));
                return Ok(());
            }
            let add = kind == SetAction::AddTo;
            let n = c
                .change(
                    "SELECTIONSET",
                    |d| if add { model::add_to_set(d, &s.name, &ids) } else { model::remove_from_set(d, &s.name, &ids) },
                )?
                .unwrap_or(0);
            let total = model::find_set(&c.doc(), &s.name).map_or(0, |s| s.ids.len());
            let vars = [("name", s.name.clone()), ("n", n.to_string()), ("total", total.to_string())];
            c.print(&c.tv(if add { "selsets.set.addto.done" } else { "selsets.set.removefrom.done" }, &vars));
        }
        SetAction::Delete => {
            c.change("SELECTIONSET", |d| model::delete_set(d, &s.name))?;
            c.print(&c.tv("selsets.set.deleted", &[("name", s.name.clone())]));
        }
        SetAction::Select | SetAction::Add | SetAction::Remove | SetAction::Reveal => {
            let (mine, ids) = {
                let d = c.doc();
                (model::here(&d, &s), model::pickable(&d, &s))
            };
            if !s.ids.is_empty() && mine.is_empty() {
                c.print(&c.tv("selsets.set.other_space", &[("name", s.name.clone())]));
                return Ok(());
            }
            if kind == SetAction::Reveal {
                let reach = model::out_of_reach(&c.doc(), &s);
                let all: Vec<u64> = reach.hidden.iter().chain(&reach.off).chain(&reach.locked).copied().collect();
                if all.is_empty() {
                    c.print(&c.tv("selsets.reveal.nothing", &[("name", s.name.clone())]));
                    return Ok(());
                }
                c.sh().host.borrow_mut().reveal_objects(&all);
                let vars = [
                    ("name", s.name.clone()),
                    ("hidden", reach.hidden.len().to_string()),
                    ("off", reach.off.len().to_string()),
                    ("locked", reach.locked.len().to_string()),
                ];
                c.print(&c.tv("selsets.reveal.done", &vars));
                return Ok(());
            }
            let next: Vec<u64> = match kind {
                SetAction::Select => IdSet::from_vec(ids.clone()).0,
                SetAction::Add => {
                    let mut next = IdSet::from_vec(c.sh().host.borrow().selection());
                    for id in &ids {
                        next.add(*id);
                    }
                    next.0
                }
                _ => {
                    let out: HashSet<u64> = s.ids.iter().copied().collect();
                    IdSet::from_vec(c.sh().host.borrow().selection()).0.into_iter().filter(|id| !out.contains(id)).collect()
                }
            };
            c.set_selection(&next);
            let key = match kind {
                SetAction::Select => "selsets.set.select.done",
                SetAction::Add => "selsets.set.add.done",
                _ => "selsets.set.remove.done",
            };
            c.print(&c.tv(key, &named(next.len())));
            let missing = s.ids.len().saturating_sub(ids.len());
            if kind != SetAction::Remove && missing > 0 {
                c.print(&c.tv("selsets.set.left_out", &[("n", missing.to_string())]));
            }
        }
    }
    Ok(())
}

/// The sets, one line each (`setLines`).
fn set_lines(c: &Ctx) {
    let sets = model::list_sets(&c.doc());
    if sets.is_empty() {
        c.print(&c.t("selsets.set.none"));
    }
    for s in sets {
        c.print(&c.tv("selsets.set.line", &[("name", s.name), ("n", s.ids.len().to_string())]));
    }
}

/// `-QSELECT`: run a saved Quick select filter by name; `?` lists them, Enter ends.
pub async fn qselect_line(c: Ctx) -> R {
    if model::list_filters(&c.doc()).is_empty() {
        c.print(&c.t("selsets.filter.none"));
        return Ok(());
    }
    let current: Vec<u64> = {
        let sel = c.sh().host.borrow().selection();
        let d = c.doc();
        sel.into_iter().filter(|id| d.get(*id).is_some()).collect()
    };
    loop {
        let name = ask_name(&c, "selsets.filter.ask").await?;
        if name.is_empty() {
            return Ok(());
        }
        if name == "?" {
            for f in model::list_filters(&c.doc()) {
                c.print(&format!("  {}", f.name));
            }
            continue;
        }
        let Some(f) = model::find_filter(&c.doc(), &name) else {
            c.print(&c.tv("selsets.filter.unknown", &[("name", name)]));
            continue;
        };
        let found = run_filter(&c.doc(), &f, &current);
        c.set_selection(&found);
        c.print(&c.tv("cmd.qs.done", &[("n", found.len().to_string())]));
        return Ok(());
    }
}

/// `quickSelectAtPrompt` (selsets-prompt.js), the path without a dialog: ask a saved filter by name → the objects it
/// matches among those that can be selected (`current` is what the prompt holds: a filter saved for "the selection"
/// looks only inside it), or `None` when there is nothing to take (no filter saved, no name, no such filter).
pub(crate) async fn quick_select_at_prompt(c: &Ctx, current: &[u64]) -> R<Option<Vec<u64>>> {
    if model::list_filters(&c.doc()).is_empty() {
        c.print(&c.t("selsets.filter.none"));
        return Ok(None);
    }
    let name = ask_name(c, "selsets.filter.ask").await?;
    if name.is_empty() {
        return Ok(None);
    }
    let Some(f) = model::find_filter(&c.doc(), &name) else {
        c.print(&c.tv("selsets.filter.unknown", &[("name", name)]));
        return Ok(None);
    };
    let found = run_filter(&c.doc(), &f, current);
    Ok(Some(found))
}

/// The command line of both commands (`commandLine`).
async fn command_line(c: &Ctx) -> R {
    // English option labels: `opt` shows opt.<word> from the catalog when it has one
    let options = vec![
        c.opt("S", "Save"),
        c.opt("SE", "SElect"),
        c.opt("A", "Add"),
        c.opt("R", "Remove"),
        c.opt("AT", "AddTo"),
        c.opt("RF", "RemoveFrom"),
        c.opt("RV", "ReVeal"),
        c.opt("REN", "REName"),
        c.opt("D", "Delete"),
        c.opt("?", "?"),
    ];
    let k = answer(&c.keyword(c.t("selsets.cmd.option"), Opts { options, default: Some(Def::Str("?".into())), ..Opts::default() }).await?)
        .to_uppercase();
    if k == "?" {
        set_lines(c);
        return Ok(());
    }
    if k == "S" {
        let ids = c.select(Some(c.t("selsets.cmd.select")), false).await?;
        if ids.is_empty() {
            return Ok(());
        }
        let name = ask_name(c, "selsets.cmd.name").await?;
        if name.is_empty() {
            return Ok(());
        }
        let n = c.change("SELECTIONSET", |d| model::save_set(d, &name, &ids.0))?;
        if n == 0 {
            c.print(&c.t("selsets.set.nothing"));
        } else {
            let kept = model::find_set(&c.doc(), &name).map_or_else(|| name.clone(), |s| s.name);
            c.print(&c.tv("selsets.set.saved", &[("name", kept), ("n", n.to_string())]));
        }
        return Ok(());
    }
    let name = ask_name(c, "selsets.cmd.name").await?;
    if name.is_empty() {
        return Ok(());
    }
    let kind = match k.as_str() {
        "REN" => {
            let to = ask_name(c, "selsets.cmd.newname").await?;
            if c.change("SELECTIONSET", |d| model::rename_set(d, &name, &to))? {
                c.print(&c.tv("selsets.set.renamed", &[("from", name), ("to", to)]));
            } else {
                c.print(&c.tv("selsets.set.rename.bad", &[("name", to)]));
            }
            return Ok(());
        }
        "SE" => SetAction::Select,
        "A" => SetAction::Add,
        "R" => SetAction::Remove,
        "AT" => SetAction::AddTo,
        "RF" => SetAction::RemoveFrom,
        "RV" => SetAction::Reveal,
        "D" => SetAction::Delete,
        _ => return Ok(()),
    };
    set_action(c, kind, &name, None)
}

/// `SELECTIONSET` (`NAMEDSEL`): the Selection sets panel when the host has one, else the command line.
pub async fn selectionset(c: Ctx) -> R {
    if c.sh().host.borrow_mut().selection_sets_panel() {
        return Ok(());
    }
    command_line(&c).await
}

/// `-SELECTIONSET`: the same from the command line.
pub async fn selectionset_line(c: Ctx) -> R {
    command_line(&c).await
}
