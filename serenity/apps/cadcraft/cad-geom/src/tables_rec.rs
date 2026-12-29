//! tables-cad.js (CadCraft 0.17.0), the half that stands on the table engine ([`crate::tables`]): the record read back from a
//! DWG or DXF table, what a table reference gets when a file is read, the block that draws a table, where a placed table's cells
//! are in the drawing, its CSV and summary. The first halves of `recordFromDwg`, `recordFromDxf`, `dwgTableFields` and
//! `dxfTableFields` are in [`crate::tables_cad`]. The record's own plain-text conversion of a cell (`mtext.js` `plainOf`) and
//! the field evaluator (fields-cad.js) are arguments, as in the JavaScript, where they are imports and a setter.

use cc_cad::Obj;
use cc_cad::entity::{Entity, Geo, Text, num};
use cc_cad::js;
use serde_json::{Value, json};

use crate::geom::{m_apply, m_inverse, text_width};
use crate::tables::{self, Eval, Geo as Layout, Rec};
use crate::tables_cad::{self, TABLE_APP};
use cc_geom::P2;

/// `measure(s, h) = textWidth(s, { h })`.
pub fn measure(s: &str, h: f64) -> f64 {
    text_width(s, &Text { x: 0.0, y: 0.0, h, s: String::new(), rot: None, ha: None, va: None, wf: None, ww: None, ls: None })
}

/// `recordFromDwg(e, db)`: a DWG reader's ACAD_TABLE entity and its file as a record, or None (no cell data read).
pub fn record_from_dwg(e: &Value, db: &Value, plain: &dyn Fn(&str) -> String) -> Option<Rec> {
    let t = e.get("table").filter(|t| js::truthy(Some(t)))?;
    let styles = tables_cad::file_styles_for_dwg_table(e, db);
    tables::from_file_table(t, plain, styles.as_ref())
}

/// `recordFromDxf(groups)`: a DXF ACAD_TABLE's groups as a record, or None.
pub fn record_from_dxf(groups: &Value, plain: &dyn Fn(&str) -> String) -> Option<Rec> {
    let t = tables_cad::file_table_from_dxf(groups)?;
    tables::from_file_table(&t, plain, None)
}

/// `dxfTableFields(groups)`: what to spread on the reference to the block that draws a DXF table (`{ block, x, y, sx, sy, rot,
/// _tblFile? }`), or None when it names no block.
pub fn dxf_table_fields(groups: &Value, plain: &dyn Fn(&str) -> String) -> Option<Obj> {
    let mut out = tables_cad::dxf_table_placement(groups)?;
    if let Some(rec) = record_from_dxf(groups, plain) {
        let mut r = rec;
        r.block_cells = None;
        out.insert("_tblFile".into(), r.to_value());
    }
    Some(out)
}

/// `dwgTableFields(e, db)`: where a DWG's table goes and what it carries (`{ x, y, sx, sy, rot, _tblFile?, _dwg? }`).
pub fn dwg_table_fields(e: &Value, db: &Value, plain: &dyn Fn(&str) -> String) -> Obj {
    let mut out = tables_cad::dwg_table_placement(e);
    let Some(mut rec) = record_from_dwg(e, db, plain) else {
        return out;
    };
    let block_cells = rec.block_cells.unwrap_or(0);
    rec.block_cells = None;
    let rv = rec.to_value();
    let src = tables_cad::dwg_table_src(e, db);
    let mut d = Obj::new();
    d.insert("type".into(), json!("ACAD_TABLE"));
    d.insert("src".into(), src);
    d.insert("sig".into(), json!(tables_cad::fnv(&js::json_stringify(&rv))));
    if block_cells != 0 {
        d.insert("blockCells".into(), json!(block_cells));
    }
    out.insert("_tblFile".into(), rv);
    out.insert("_dwg".into(), Value::Object(d));
    out
}

/// `tableEntities(rec, { field, pieces })`: the block's objects for a record: fills first (under the borders and the text), then
/// borders, then text. A big table's other pieces ride on the block's own objects (points at the corner when it has too few).
pub fn table_entities(rec: &Rec, field: Option<tables::Field>, pieces: Option<&[Vec<String>]>) -> Vec<Value> {
    let g = tables::layout(rec, &Eval { field, measure: Some(&measure) }, None);
    let bc = rec.style.borders.c.clone().unwrap_or(Value::Null);
    let mut ents: Vec<Value> = Vec::new();
    for f in &g.fills {
        ents.push(json!({ "type": "hatch", "layer": "0", "color": f.color, "solid": true, "loops": [tables_cad::rect_loop(f.x0, f.y0, f.x1, f.y1).iter().map(|v| num(*v)).collect::<Vec<_>>()] }));
    }
    for l in &g.lines {
        ents.push(json!({ "type": "line", "layer": "0", "color": bc, "x1": num(l.x1), "y1": num(l.y1), "x2": num(l.x2), "y2": num(l.y2) }));
    }
    for x in &g.texts {
        ents.push(json!({ "type": "text", "layer": "0", "color": x.color.clone().unwrap_or(Value::Null), "x": num(x.x), "y": num(x.y), "h": num(x.h), "s": x.s, "ha": x.ha, "va": x.va, "rot": 0 }));
    }
    if let Some(pieces) = pieces.filter(|p| p.len() > 1) {
        while ents.len() < pieces.len().saturating_sub(1) {
            ents.push(json!({ "type": "point", "layer": "0", "color": null, "x": 0, "y": 0 }));
        }
        for (p, piece) in pieces.iter().enumerate().skip(1) {
            if let Some(Value::Object(o)) = ents.get_mut(p.saturating_sub(1)) {
                let items: Vec<Value> = piece.iter().map(|s| json!([1000, s])).collect();
                o.insert("xd".into(), json!({ TABLE_APP: items }));
            }
        }
    }
    ents
}

/// `tableGeo(doc, e)` for a record already read from the reference.
pub fn table_geo(rec: &Rec, field: Option<tables::Field>) -> Layout {
    tables::layout(rec, &Eval { field, measure: Some(&measure) }, None)
}

/// `cellAtPoint(doc, e, p)`: the cell under a world point, or None (outside the table, or the reference has no inverse).
pub fn cell_at_point(rec: &Rec, e: &Entity, p: P2, field: Option<tables::Field>) -> Option<(usize, usize)> {
    if !matches!(e.geo, Geo::Insert(_)) {
        return None;
    }
    let geo = table_geo(rec, field);
    let inv = m_inverse(&tables_cad::matrix_of(e))?;
    let q = m_apply(&inv, p);
    tables::cell_at(&geo, q.x, q.y)
}

/// `cellCorners(doc, e, r, c)`: the four corners of a cell (its whole merge) in world coordinates: top left, top right, bottom right,
/// bottom left.
pub fn cell_corners(rec: &Rec, e: &Entity, r: usize, c: usize, field: Option<tables::Field>) -> Option<[P2; 4]> {
    let geo = table_geo(rec, field);
    let k = geo.cells.iter().find(|k| r >= k.r && r <= k.r1 && c >= k.c && c <= k.c1)?;
    let m = tables_cad::matrix_of(e);
    let pt = |x: f64, y: f64| m_apply(&m, P2 { x, y });
    Some([pt(k.x0, k.y0), pt(k.x1, k.y0), pt(k.x1, k.y1), pt(k.x0, k.y1)])
}

/// `tableCsv(doc, e)`: the table as CSV text.
pub fn table_csv(rec: &Rec, field: Option<tables::Field>) -> String {
    tables::to_csv(&tables::table_rows(rec, &Eval { field, measure: None }), ",", true)
}

/// `tableShown(doc, e)`: what every cell shows (fields and formulas worked out).
pub fn table_shown(rec: &Rec, field: Option<tables::Field>) -> Vec<Vec<String>> {
    tables::display(rec, &Eval { field, measure: None })
}

/// `tableSummary(doc, e)`: `{ rows, cols, style, link, note }`.
pub fn table_summary(rec: &Rec) -> Value {
    json!({ "rows": rec.rows.len(), "cols": rec.cols.len(), "style": rec.style.name, "link": rec.link.clone().unwrap_or_default(), "note": rec.note.clone().unwrap_or_default() })
}

/// `sameShown(own, file)`: does CadCraft's record still say what the file's table shows? Cells with fields are not compared.
pub fn same_shown(own: &Rec, file: &Rec) -> bool {
    if own.rows.len() != file.rows.len() || own.cols.len() != file.cols.len() {
        return false;
    }
    let a = tables::display(own, &Eval::default());
    let b = tables::display(file, &Eval::default());
    let norm = |s: &str| -> String { s.split(js::is_ws).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ") };
    for (r, row) in a.iter().enumerate() {
        for (c, shown) in row.iter().enumerate() {
            let raw = match own.cells.get(r).and_then(|x| x.get(c)) {
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.get("s").map(js::to_js_string).unwrap_or_default(),
                None => String::new(),
            };
            if raw.contains("%<") {
                continue;
            }
            let other = b.get(r).and_then(|x| x.get(c)).map(String::as_str).unwrap_or("undefined");
            if norm(shown) != norm(other) {
                return false;
            }
        }
    }
    true
}
