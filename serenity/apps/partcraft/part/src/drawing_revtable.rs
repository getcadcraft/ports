//! drawing-revtable.js (0.16 MW.1016, 0.17.0): the revision table's columns: which are drawn, in what order, under what headings and
//! how wide. `drawing.revTable = { cols: [{ k: 'rev' | 'desc' | 'date' | 'by', head?: 1 to 24 characters, w?: 4 to 120 mm }] }`. The
//! list's order is the order drawn, a column left out is not drawn, 'rev' is always there. No key: today's table.

use crate::{js, jv};
use serde_json::Value;

pub const REV_KEYS: [&str; 4] = ["rev", "desc", "date", "by"];
pub const REV_HEAD_MAX: usize = 24;
pub const REV_W_MIN: f64 = 4.0;
pub const REV_W_MAX: f64 = 120.0;
const DESC_MIN: f64 = 20.0;
const BLOCK: f64 = 150.0;
const ROOM: f64 = 40.0;

/// `REV_WIDTHS[k]`: `rev` 12, `date` 22, `by` 18 (`desc` takes what is left of the block).
pub fn rev_width(k: &str) -> Option<f64> {
    match k {
        "rev" => Some(12.0),
        "date" => Some(22.0),
        "by" => Some(18.0),
        _ => None,
    }
}

/// `readRevTable(raw)`: a clean copy of a file's `revTable`, or None when it is not a good one.
pub fn read_rev_table(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| jv::truthy(Some(r)) && r.is_object())?;
    let list = raw.get("cols").and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= REV_KEYS.len())?;
    let mut seen: Vec<&str> = Vec::new();
    let mut cols: Vec<Value> = Vec::new();
    for c in list {
        let c = c.as_object().filter(|_| jv::truthy(Some(c)))?;
        let k = c.get("k").and_then(Value::as_str).filter(|k| REV_KEYS.contains(k))?;
        if seen.contains(&k) {
            return None;
        }
        seen.push(k);
        let mut out = jv::obj(vec![("k", Value::String(k.into()))]);
        if let Some(h) = c.get("head") {
            let h = h.as_str().filter(|h| {
                !h.is_empty() && js::len16(h) <= REV_HEAD_MAX && !h.chars().any(|ch| ch <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&ch))
            })?;
            jv::set(&mut out, "head", Value::String(h.into()));
        }
        if let Some(w) = c.get("w") {
            let n = jv::finite(Some(w)).filter(|n| (REV_W_MIN..=REV_W_MAX).contains(n))?;
            jv::set(&mut out, "w", jv::num(n));
        }
        cols.push(out);
    }
    seen.contains(&"rev").then(|| jv::obj(vec![("cols", Value::Array(cols))]))
}

/// One drawn column: its key, its own heading (None = the default word) and its width in mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Col {
    pub k: String,
    pub head: Option<String>,
    pub w: f64,
}

/// What `revColumns` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct RevColumns {
    pub cols: Vec<Col>,
    pub width: f64,
    /// The typed widths do not fit.
    pub cramped: bool,
}

/// `revColumns(revTable, sheetW, margin)`: the columns drawn on a sheet `sheet_w` wide whose border stands `margin` in from the edge.
/// With typed widths that do not fit, the description gives way first, then every column shrinks alike.
pub fn rev_columns(rev_table: Option<&Value>, sheet_w: f64, margin: f64) -> RevColumns {
    let have = rev_table.is_some_and(|r| jv::truthy(Some(r)));
    let cap = sheet_w - 2.0 * margin - ROOM;
    let base = js::min(BLOCK, cap);
    let list: Vec<Value> = match rev_table.and_then(|r| r.get("cols")).and_then(Value::as_array) {
        Some(a) if have => a.clone(),
        _ => REV_KEYS.iter().map(|k| jv::obj(vec![("k", Value::String((*k).into()))])).collect(),
    };
    let mut cols: Vec<Col> = list
        .iter()
        .map(|c| {
            let k = jv::s(c, "k").to_string();
            let head = c.get("head").filter(|h| jv::truthy(Some(h))).map(|h| js::str_of(Some(h)));
            let w = if jv::nullish(c.get("w")) { rev_width(&k).unwrap_or(0.0) } else { jv::as_num(c.get("w")).unwrap_or(f64::NAN) };
            Col { k, head, w }
        })
        .collect();
    let fixed = cols.iter().fold(0.0, |n, c| n + if c.k == "desc" { 0.0 } else { c.w });
    let own_desc = list.iter().find(|c| jv::is_str(c.get("k"), "desc")).and_then(|c| c.get("w")).filter(|w| !w.is_null());
    let mut width;
    let mut cramped = false;
    let desc_at = cols.iter().position(|c| c.k == "desc");
    if let Some(i) = desc_at
        && let Some(d) = cols.get_mut(i)
    {
        d.w = match own_desc {
            Some(w) => jv::as_num(Some(w)).unwrap_or(f64::NAN),
            None if have => js::max(DESC_MIN, base - fixed),
            None => base - fixed,
        };
    }
    let desc_w = desc_at.and_then(|i| cols.get(i)).map(|d| d.w);
    width = fixed + desc_w.unwrap_or(0.0);
    if have && width > cap + 1e-9 {
        cramped = true;
        if let Some(i) = desc_at
            && let Some(d) = cols.get_mut(i)
        {
            d.w = js::max(js::min(DESC_MIN, d.w), d.w - (width - cap));
            width = fixed + d.w;
        }
        if width > cap {
            let k = cap / width;
            for c in &mut cols {
                c.w *= k;
            }
            width = cap;
        }
    }
    RevColumns { cols, width: if have { width } else { base }, cramped }
}
