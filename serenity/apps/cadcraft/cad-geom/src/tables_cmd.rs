//! tables-cmd.js (CadCraft 0.17.0), the parts of the table commands that are not prompts: the table styles of a drawing, reading
//! cells from text, the cells last copied, pasting a block into a table, finding the cell a double-click means, the next cell of
//! a table, names of files and links, and the tables that follow an edited style. The commands themselves (TABLE, TABLEPASTE,
//! TABLEDIT, TABLESTYLE, TABLEEXPORT, DATALINK, DATALINKUPDATE) only ask and call these; they are not in this module.
//! `cleanStyles` and `cleanLinks` of tables-file.js, which the styles and links of a drawing need, are here too.

use cc_cad::Obj;
use cc_cad::doc::{Doc, DocError};
use cc_cad::entity::Entity;
use cc_cad::js;
use cc_geom::P2;
use serde_json::{Value, json};

use crate::tables::{
    self, Block, FromRows, MAX_CELLS, MAX_NAME, PasteWhy, Range, Rec, Style, anchor_of, cell_name, clean_style, default_style,
};
use crate::tables_doc::{Found, cell_at_point_of, edit_table, find_table, set_table, table_of, table_shown_of, tables_of};
use crate::tables_rec::measure;

/// tables-file.js `text(v, n)`: control characters to blanks, trimmed, cut to `n` UTF-16 units.
fn text(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    };
    let s: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), n)
}

/// tables-file.js `cleanStyles(v)`: the table styles of a drawing (200 at most, names once, case aside).
pub fn clean_styles(v: Option<&Value>) -> Vec<Style> {
    let mut out: Vec<Style> = Vec::new();
    for s in v.and_then(Value::as_array).map(|a| a.iter().take(200)).into_iter().flatten() {
        if !s.is_object() {
            continue;
        }
        let st = clean_style(Some(s), 2.5);
        if out.iter().any(|o| o.name.to_lowercase() == st.name.to_lowercase()) {
            continue;
        }
        out.push(st);
    }
    out
}

/// A link of a drawing to a file its tables were made from.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub name: String,
    pub file: String,
    pub at: String,
    pub rows: u64,
    pub cols: u64,
}
impl Link {
    pub fn to_value(&self) -> Value {
        json!({ "name": self.name, "file": self.file, "at": self.at, "rows": self.rows, "cols": self.cols })
    }
}
/// `/^\d{4}-\d\d-\d\dT[\d:.]+Z$/`
fn iso_stamp(s: &str) -> bool {
    let b = s.as_bytes();
    let d = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    if b.len() < 13
        || !(0..4).all(d)
        || b.get(4) != Some(&b'-')
        || !d(5)
        || !d(6)
        || b.get(7) != Some(&b'-')
        || !d(8)
        || !d(9)
        || b.get(10) != Some(&b'T')
    {
        return false;
    }
    let tail = b.get(11..b.len().saturating_sub(1)).unwrap_or(&[]);
    b.last() == Some(&b'Z') && !tail.is_empty() && tail.iter().all(|c| c.is_ascii_digit() || *c == b':' || *c == b'.')
}
/// A whole number of at least 0 (`Number.isInteger(v) && v >= 0`), else 0.
fn count_of(v: Option<&Value>) -> u64 {
    match v.and_then(Value::as_f64) {
        Some(x) if x.is_finite() && x.fract() == 0.0 && x >= 0.0 => x as u64,
        _ => 0,
    }
}
/// tables-file.js `cleanLinks(v)`: the data links of a drawing (500 at most, names once, case aside).
pub fn clean_links(v: Option<&Value>) -> Vec<Link> {
    let mut out: Vec<Link> = Vec::new();
    for l in v.and_then(Value::as_array).map(|a| a.iter().take(500)).into_iter().flatten() {
        let name = text(l.get("name"), MAX_NAME);
        if name.is_empty() || out.iter().any(|o| o.name.to_lowercase() == name.to_lowercase()) {
            continue;
        }
        let at = match l.get("at") {
            Some(Value::String(s)) if iso_stamp(s) => s.clone(),
            _ => String::new(),
        };
        out.push(Link { name, file: text(l.get("file"), 255), at, rows: count_of(l.get("rows")), cols: count_of(l.get("cols")) });
    }
    out
}

/// `tableStyles(doc)`: Standard (sized by the current text height) first, then the named ones.
pub fn table_styles(doc: &Doc) -> Vec<Style> {
    let own = clean_styles(doc.meta.get("tableStyles"));
    if own.iter().any(|s| s.name.to_lowercase() == "standard") {
        return own;
    }
    let h = if doc.current.text_height == 0.0 || doc.current.text_height.is_nan() { 2.5 } else { doc.current.text_height };
    let mut all = vec![default_style(Some(h), "Standard")];
    all.extend(own);
    all
}
/// `currentTableStyle(doc)`
pub fn current_table_style(doc: &Doc) -> Style {
    let all = table_styles(doc);
    let cur = doc.meta.get("tableStyle").filter(|v| js::truthy(Some(v))).map(js::to_js_string).unwrap_or_default().to_lowercase();
    all.iter().find(|s| s.name.to_lowercase() == cur).or(all.first()).cloned().unwrap_or_else(|| default_style(None, "Standard"))
}
/// `findStyle(doc, name)`
pub fn find_style(doc: &Doc, name: &str) -> Option<Style> {
    let want = js::trim(name).to_lowercase();
    table_styles(doc).into_iter().find(|s| s.name.to_lowercase() == want)
}
/// `saveStyle(doc, style, { current })`: keep a style in the drawing (one undo step). → the cleaned style
pub fn save_style(doc: &mut Doc, style: &Value, current: bool) -> Result<Style, DocError> {
    let st = clean_style(Some(style), 2.5);
    doc.change("TABLESTYLE", |d| {
        let mut list: Vec<Value> = clean_styles(d.meta.get("tableStyles"))
            .into_iter()
            .filter(|s| s.name.to_lowercase() != st.name.to_lowercase())
            .map(|s| s.to_value())
            .collect();
        list.push(st.to_value());
        let mut patch = Obj::new();
        patch.insert("tableStyles".into(), Value::Array(list));
        if current {
            patch.insert("tableStyle".into(), json!(st.name));
        }
        d.set_meta(&patch)
    })?;
    Ok(st)
}

/// Why `rowsFromText` gave no rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowsErr {
    /// "tables.paste.empty"
    Empty,
    /// "tables.toobig"
    TooBig,
}
/// `rowsFromText(c, text)`: text to rows, or the reason (the command prints its message).
pub fn rows_from_text(text: &str) -> Result<Vec<Vec<String>>, RowsErr> {
    let (rows, _) = tables::parse_delimited(text, None);
    if rows.is_empty() {
        return Err(RowsErr::Empty);
    }
    let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
    if rows.len().saturating_mul(widest) > MAX_CELLS {
        return Err(RowsErr::TooBig);
    }
    Ok(rows)
}
/// What `tableFromText` builds (the command then places it): the record of `rows` in a style, or None (too big).
pub fn table_from_rows_in(rows: &[Vec<String>], style: &Style, link: Option<&str>) -> Option<Rec> {
    let list = Value::Array(rows.iter().map(|r| Value::Array(r.iter().map(|s| json!(s)).collect())).collect());
    tables::table_from_rows(
        &list,
        &FromRows {
            h: Some(style.data.h),
            header: Some(rows.len() > 1),
            title: String::new(),
            style: Some(style.to_value()),
            measure: Some(&measure),
            note: None,
            link: link.map(str::to_string),
        },
    )
}
/// `tablesLooksLikeCells(text)`: does this clipboard text look like spreadsheet cells (a tab in it, and a line with more than one)?
pub fn tables_looks_like_cells(text: &str) -> bool {
    if js::trim(text).is_empty() || text.encode_utf16().count() > 2_000_000 || !text.contains('\t') {
        return false;
    }
    let (rows, _) = tables::parse_delimited(text, None);
    !rows.is_empty() && rows.iter().any(|r| r.len() > 1)
}

/// The cells last copied from a table (`cellClip`): the block and its text.
#[derive(Clone, Debug)]
pub struct CellClip {
    pub block: Block,
    pub text: String,
}
/// `tablesCellClip(text)`: the cells last copied, when `text` (what the system clipboard holds now) is still theirs, or when no text is given.
pub fn tables_cell_clip<'a>(clip: &'a Option<CellClip>, text: Option<&str>) -> Option<&'a Block> {
    let c = clip.as_ref()?;
    match text {
        None => Some(&c.block),
        Some(t) => {
            let norm = t.replace("\r\n", "\n").replace('\r', "\n");
            (norm == c.text).then_some(&c.block)
        }
    }
}
/// `tablesCopy(doc, id, range)`: copy a block of a table's cells (grown to take whole merged cells). → (text, range)
pub fn tables_copy(doc: &Doc, id: u64, range: Range, clip: &mut Option<CellClip>) -> Option<(String, Range)> {
    let tb = find_table(doc, id)?;
    let rg = tables::whole_range(&tb.rec, range);
    let shown = table_shown_of(doc, &tb.ent);
    let block = tables::copy_block(&tb.rec, rg.r0, rg.c0, rg.r1, rg.c1, &tables::Eval::default(), shown.as_ref())?;
    let text = tables::block_text(&block);
    *clip = Some(CellClip { block, text: text.clone() });
    Some((text, rg))
}

/// What `pasteCells` did (the command prints the message that goes with it).
#[derive(Clone, Debug, PartialEq)]
pub enum Pasted {
    /// no such table
    NoTable,
    /// refused: "tables.paste.cutsmerge" (Merge), "tables.toobig" (Size) or "tables.edit.refused" (Out)
    Refused { why: PasteWhy, cell: String },
    /// "tables.toobig"
    TooBig,
    /// done: "tables.paste.cells.grew" (when it grew) or "tables.paste.cells.done"
    Done { grew: bool, rows: usize, cols: usize, cell: String },
}
/// `pasteCells(c, at, block)`: paste a block with its top left cell at (r, c), one undo step.
pub fn paste_cells(doc: &mut Doc, id: u64, r: usize, c: usize, block: &Block, sizes: bool) -> Result<Pasted, DocError> {
    let Some(tb) = find_table(doc, id) else { return Ok(Pasted::NoTable) };
    let (ar, ac, _, _) = anchor_of(&tb.rec, r, c);
    let cell = cell_name(ar, ac);
    let (ri, ci) = (i64::try_from(ar).unwrap_or(0), i64::try_from(ac).unwrap_or(0));
    if let Some(why) = tables::paste_block_why(&tb.rec, ri, ci, block) {
        return Ok(Pasted::Refused { why, cell });
    }
    let rows = block.cells.len();
    let cols = block.cells.first().map_or(0, Vec::len);
    let grew = ar.saturating_add(rows) > tb.rec.rows.len() || ac.saturating_add(cols) > tb.rec.cols.len();
    if edit_table(doc, id, |rec| tables::paste_block(rec, ri, ci, block, sizes), "TABLEDIT")?.is_none() {
        return Ok(Pasted::TooBig);
    }
    Ok(Pasted::Done { grew, rows, cols, cell })
}

/// `tablesDoubleClick(doc, e, p)`: the cell a double-click at `p` means: the object under the pointer (`e`), or else the topmost table
/// of the open space that can be edited. → (id, r, c), which TABLEDIT then starts on.
pub fn tables_double_click(doc: &Doc, e: Option<&Entity>, p: P2) -> Option<(u64, usize, usize)> {
    let list: Vec<Entity> = match e {
        Some(e) => vec![e.clone()],
        None => {
            let mut v: Vec<Entity> = doc
                .entities()
                .filter(|x| {
                    matches!(x.geo, cc_cad::entity::Geo::Insert(_)) && js::truthy(x.extra.get("xd")) && doc.visible(x) && doc.editable(x)
                })
                .cloned()
                .collect();
            v.reverse();
            v
        }
    };
    for x in &list {
        if table_of(x, Some(doc)).is_none() {
            continue;
        }
        if let Some((r, c)) = cell_at_point_of(doc, x, p) {
            return Some((x.id.unwrap_or(0), r, c));
        }
    }
    None
}

/// `anchorCell(rec, p)`: the top left cell of the merge a cell is in.
pub fn anchor_cell(rec: &Rec, r: usize, c: usize) -> (usize, usize) {
    let (ar, ac, _, _) = anchor_of(rec, r, c);
    (ar, ac)
}
/// `nextCell(rec, at, move)`: the cell after (Tab) or before (`left`, Shift+Tab) this one, row by row; None at the table's end.
pub fn next_cell(rec: &Rec, r: usize, c: usize, left: bool) -> Option<(usize, usize)> {
    let nc = rec.cols.len();
    let n = rec.rows.len().saturating_mul(nc);
    let mut i = i64::try_from(r.saturating_mul(nc).saturating_add(c)).ok()?;
    let n_i = i64::try_from(n).ok()?;
    for _ in 0..n {
        i += if left { -1 } else { 1 };
        if i < 0 || i >= n_i {
            return None;
        }
        let iu = usize::try_from(i).ok()?;
        let (rr, cc) = (iu.checked_div(nc)?, iu.checked_rem(nc)?);
        let (ar, ac, _, _) = anchor_of(rec, rr, cc);
        if ar == rr && ac == cc {
            return Some((rr, cc));
        }
    }
    None
}

/// `/\.[^.]+$/` replaced by nothing: the last dot and what follows it, when something does.
fn drop_extension(s: &str) -> &str {
    match s.rfind('.') {
        Some(i) if i + 1 < s.len() => s.get(..i).unwrap_or(s),
        _ => s,
    }
}
/// `csvFileName(doc, stem)`
pub fn csv_file_name(meta_name: Option<&Value>, stem: &str) -> String {
    let name = match meta_name {
        Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
        _ => "Drawing1".to_string(),
    };
    let joined = format!("{} {stem}", drop_extension(&name));
    let mut out = String::new();
    let mut in_run = false;
    for c in joined.chars() {
        if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !in_run {
                out.push('-');
            }
            in_run = true;
        } else {
            out.push(c);
            in_run = false;
        }
    }
    format!("{}.csv", js::slice16(js::trim(&out), 120))
}
/// `fmtL(c, v)`: a length in the drawing's units.
pub fn fmt_l(doc: &Doc, v: f64) -> String {
    let (lunits, prec) = crate::units::units_of(Some(&doc.meta));
    crate::units::format_length(v, f64::from(lunits), Some(&json!(prec)))
}
/// `linksOf(doc)`
pub fn links_of(doc: &Doc) -> Vec<Link> {
    clean_links(doc.meta.get("dataLinks"))
}
/// `linkedTables(doc, name)`: the tables made from a link's file.
pub fn linked_tables(doc: &Doc, name: &str) -> Vec<Found> {
    let want = name.to_lowercase();
    tables_of(doc).into_iter().filter(|x| x.rec.link.clone().unwrap_or_default().to_lowercase() == want).collect()
}
/// `freeLinkName(doc, file)`: a name for a new link that no link has.
pub fn free_link_name(doc: &Doc, file: Option<&str>) -> String {
    let f = match file {
        Some(f) if !f.is_empty() => f,
        _ => "Link",
    };
    let stem: String =
        drop_extension(f).chars().map(|c| if (c as u32) < 0x20 || matches!(c, '%' | '<' | '>' | '\\' | '"') { ' ' } else { c }).collect();
    let stem = js::slice16(js::trim(&stem), MAX_NAME.saturating_sub(4));
    let stem = if stem.is_empty() { "Link".to_string() } else { stem };
    let used: Vec<String> = links_of(doc).iter().map(|l| l.name.to_lowercase()).collect();
    if !used.contains(&stem.to_lowercase()) {
        return stem;
    }
    let mut i: u64 = 2;
    loop {
        let n = format!("{stem} {i}");
        if !used.contains(&n.to_lowercase()) {
            return n;
        }
        i = i.saturating_add(1);
    }
}
/// `restyleTables(doc, st)`: tables that name a style follow it when it is edited (their own cell overrides stay). → how many
pub fn restyle_tables(doc: &mut Doc, st: &Style) -> Result<usize, DocError> {
    let mut n = 0;
    let want = st.to_value();
    for tb in tables_of(doc) {
        if tb.rec.style.name.to_lowercase() == st.name.to_lowercase()
            && js::json_stringify(&tb.rec.style.to_value()) != js::json_stringify(&want)
        {
            let id = tb.ent.id.unwrap_or(0);
            if set_table(doc, id, &tables::set_style(&tb.rec, &want).to_value(), "TABLESTYLE")?.is_some() {
                n += 1;
            }
        }
    }
    Ok(n)
}
