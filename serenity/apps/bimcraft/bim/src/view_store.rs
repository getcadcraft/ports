//! The project property sets the view modules keep their records in, read and written through the writer: `pens.js` (`setHandIn`,
//! `setPensIn`, `setViewPens`, `setViewHand`, `copyViewPensIn`) and `view-filters.js` (`setFiltersIn`, `setViewFilters`, `copyFiltersIn`,
//! `readViewFiltersRaw`, `setFollow3dIn`, `saveTemplateFiltersIn`). The rows themselves are made by `pens_file.rs` and `view_filters.rs`
//! (they take the set as the JSON object `readPset` gives).

use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::writer::{W, key_err};
use crate::jsv::jstr;
use crate::pens_file::{copy_view_pens_rows, set_hand_in_rows, set_pens_in_rows, set_view_hand_rows, set_view_pens_rows};
use crate::view_filters::{FILTERS_PSET, copy_filters_rows, set_filters_rows, tpl_key};
use crate::wapi::P;

/// The project's property set `name` as the JSON object `readPset` gives (`None` = no such set), in the file's order.
pub fn project_pset(w: &mut W, name: &str) -> R<Option<J>> {
    let Some(pj) = w.ids("IFCPROJECT").first().copied() else { return Ok(None) };
    Ok(w.read_pset_rows(pj, name)?.map(|rows| {
        let mut m = Map::new();
        for (k, v) in rows {
            m.insert(k, if matches!(v, P::Null | P::Undef) { J::Null } else { J::String(v.string()) });
        }
        J::Object(m)
    }))
}
/// The project's id (`ids(w.api, w.mid, 'IFCPROJECT')[0]`).
pub fn project_id(w: &W) -> R<cc_io_ifc::model::Id> {
    w.ids("IFCPROJECT").first().copied().ok_or_else(|| JsErr("TypeError: no project".into()))
}
/// Write rows `[[name, 'IFCTEXT', text]]` into the project's set.
pub fn write_text_rows(w: &mut W, pset: &str, rows: &J) -> R<()> {
    let pj = project_id(w)?;
    let list: Vec<(String, String, P)> = rows
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| {
                    (
                        r[0].as_str().unwrap_or("").to_string(),
                        r[1].as_str().unwrap_or("IFCTEXT").to_string(),
                        P::s(r[2].as_str().unwrap_or("")),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    w.upsert_pset(pj, pset, &list)?;
    Ok(())
}
fn done(w: &W) -> R<J> {
    Ok(json!({ "id": project_id(w)?, "ids": [] }))
}

// ---- pens.js
/// `setHandIn(w, key, hand)`
pub fn set_hand_in(w: &mut W, key: &str, hand: Option<&J>) -> R<()> {
    let ps = project_pset(w, crate::pens::VIEWPENS_PSET)?;
    write_text_rows(w, crate::pens::VIEWPENS_PSET, &set_hand_in_rows(ps.as_ref(), key, hand))
}
/// `setPensIn(w, key, list)`
pub fn set_pens_in(w: &mut W, key: &str, list: &[J]) -> R<()> {
    let ps = project_pset(w, crate::pens::VIEWPENS_PSET)?;
    write_text_rows(w, crate::pens::VIEWPENS_PSET, &set_pens_in_rows(ps.as_ref(), key, list))
}
/// `setViewPens(key, list)`: one undo step.
pub fn set_view_pens(w: &mut W, ctx: &mut Ctx<'_>, key: &str, list: &[J]) -> R<J> {
    let cleaned: Vec<J> = list.iter().filter_map(|o| crate::pens::clean_override(Some(o))).collect();
    op(w, ctx, |w, _| {
        let ps = project_pset(w, crate::pens::VIEWPENS_PSET)?;
        let rows = set_view_pens_rows(ps.as_ref(), key, &cleaned).map_err(|k| key_err(&k))?;
        write_text_rows(w, crate::pens::VIEWPENS_PSET, &rows)?;
        done(w)
    })
}
/// `setViewHand(key, hand)`: the view's line style (null or strength 0 = ruled); one undo step.
pub fn set_view_hand(w: &mut W, ctx: &mut Ctx<'_>, key: &str, hand: Option<&J>) -> R<J> {
    op(w, ctx, |w, _| {
        let ps = project_pset(w, crate::pens::VIEWPENS_PSET)?;
        let rows = set_view_hand_rows(ps.as_ref(), key, hand).map_err(|k| key_err(&k))?;
        write_text_rows(w, crate::pens::VIEWPENS_PSET, &rows)?;
        done(w)
    })
}
/// `copyViewPensIn(w, from, to, inherited)` → how many pens were copied (0 = nothing to copy).
pub fn copy_view_pens_in(w: &mut W, from: &str, to: &str, inherited: Option<&J>) -> R<usize> {
    let ps = project_pset(w, crate::pens::VIEWPENS_PSET)?;
    match copy_view_pens_rows(ps.as_ref(), from, to, inherited) {
        Some((rows, n)) => {
            write_text_rows(w, crate::pens::VIEWPENS_PSET, &rows)?;
            Ok(n)
        }
        None => Ok(0),
    }
}

// ---- view-filters.js
/// `setFiltersIn(w, key, rules)`: the rules of a view (or `tpl:<name>`) kept; `None` / `[]` takes them away.
pub fn set_filters_in(w: &mut W, key: &str, rules: Option<&J>) -> R<()> {
    let rows = set_filters_rows(key, rules).map_err(|k| key_err(&k))?;
    write_text_rows(w, FILTERS_PSET, &rows)
}
/// `setViewFilters(key, rules)`: one undo step.
pub fn set_view_filters(w: &mut W, ctx: &mut Ctx<'_>, key: &str, rules: Option<&J>) -> R<J> {
    op(w, ctx, |w, _| {
        set_filters_in(w, key, rules)?;
        done(w)
    })
}
/// `copyFiltersIn(w, from, to)` → 1 or 0.
pub fn copy_filters_in(w: &mut W, from: &str, to: &str) -> R<usize> {
    let ps = project_pset(w, FILTERS_PSET)?;
    match copy_filters_rows(ps.as_ref(), from, to) {
        Some(rows) => {
            write_text_rows(w, FILTERS_PSET, &rows)?;
            Ok(1)
        }
        None => Ok(0),
    }
}
/// `setFollow3dIn(w, name)`: make the live 3D view follow a template ('' = none).
pub fn set_follow3d_in(w: &mut W, name: &str) -> R<()> {
    write_text_rows(w, FILTERS_PSET, &json!([["ref:3d", "IFCTEXT", name]]))
}
/// `saveTemplateFiltersIn(w, name, rules)`: a view's rules put into a template (replaced); `None` / `[]` removes them.
pub fn save_template_filters_in(w: &mut W, name: &str, rules: Option<&J>) -> R<()> {
    set_filters_in(w, &tpl_key(&jstr(name)), rules)
}
