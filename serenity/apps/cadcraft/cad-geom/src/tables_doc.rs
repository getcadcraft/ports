//! tables-cad.js (CadCraft 0.17.0), the half that reads and changes a drawing: the record a table reference carries, every table
//! of a drawing, writing a record onto its reference and redrawing its block (one undo step), adding and editing tables,
//! redrawing the ones whose cells hold fields, the DWG table object a reference is saved as, and the edit hook that keeps all of
//! it true (`tablesHook`; [`install`] is `installTablesHook`). The record itself is [`crate::tables`], the pure parts of the module
//! are in [`crate::tables_rec`] and [`crate::tables_cad`].
//!
//! `setFieldEvaluator(fn)` (fields-cad.js) is [`set_field_evaluator`]: `fn(doc, text, table, r, c)`.

use std::sync::RwLock;

use cc_cad::doc::{Block, Doc, DocError, EntOp, MODEL, SpaceId};
use cc_cad::entity::{Entity, Geo};
use cc_cad::js;
use cc_cad::kindlayers::layer_for_new;
use cc_geom::P2;
use serde_json::{Map, Value, json};

use crate::tables::{self, Eval, Rec};
use crate::tables_cad::{self, TABLE_APP, free_block, is_table_block_name, pack_head, strs_of, table_drawn_by_us, with_piece0};
use crate::tables_rec::{measure, table_entities};

/// The evaluator of the "%<...>%" parts of a cell: `fn(doc, text, table, r, c)` → the text, or an error (the cell shows '####').
pub type FieldFn = fn(&Doc, &str, &Entity, usize, usize) -> Result<String, ()>;
static FIELD: RwLock<Option<FieldFn>> = RwLock::new(None);
/// `setFieldEvaluator(fn)`: fields-cad.js gives the evaluator. → the previous one.
pub fn set_field_evaluator(f: Option<FieldFn>) -> Option<FieldFn> {
    match FIELD.write() {
        Ok(mut g) => std::mem::replace(&mut *g, f),
        Err(_) => None,
    }
}
fn field_fn() -> Option<FieldFn> {
    FIELD.read().ok().and_then(|g| *g)
}

fn block_name(e: &Entity) -> &str {
    match &e.geo {
        Geo::Insert(i) => i.block.as_str(),
        _ => "",
    }
}
fn is_insert(e: &Entity) -> bool {
    matches!(e.geo, Geo::Insert(_))
}

/// `tableOf(e, doc)`: the record a reference carries (cleaned: a file is untrusted), or None. The doc is needed for a big table's
/// other pieces, which ride on the objects of its block.
pub fn table_of(e: &Entity, doc: Option<&Doc>) -> Option<Rec> {
    if !is_insert(e) {
        return None;
    }
    if js::truthy(e.extra.get("_tbl")) {
        return e.extra.get("_tbl").and_then(tables::clean_table);
    }
    let items = e.extra.get("xd").and_then(|x| x.get(TABLE_APP)).filter(|i| i.is_array());
    let items = items?;
    let blk = doc.and_then(|d| d.blocks.get(block_name(e)));
    let strs = strs_of(Some(items));
    let head = pack_head(&strs)?;
    if head.pieces == 1 {
        return tables::unpack(&strs);
    }
    let blk = blk?;
    let mut all = strs;
    for x in blk.entities.iter() {
        if let Some(it) = x.extra.get("xd").and_then(|xd| xd.get(TABLE_APP)).filter(|v| js::truthy(Some(v))) {
            all.extend(strs_of(Some(it)));
        }
    }
    tables::unpack(&all)
}

/// A table of the drawing: the reference, the space it is in and its record.
#[derive(Clone, Debug)]
pub struct Found {
    pub ent: Entity,
    pub space: SpaceId,
    pub rec: Rec,
}

fn spaces_of(doc: &Doc) -> Vec<SpaceId> {
    let mut v = vec![MODEL];
    v.extend(doc.layouts.iter().map(|l| l.space));
    v
}

/// `tablesOf(doc)`: every table of the drawing with the space each is in.
pub fn tables_of(doc: &Doc) -> Vec<Found> {
    let mut out = Vec::new();
    for s in spaces_of(doc) {
        let Some(m) = doc.space_map(s) else { continue };
        for e in m.values() {
            if !is_insert(e) || !(js::truthy(e.extra.get("_tbl")) || js::truthy(e.extra.get("xd").and_then(|x| x.get(TABLE_APP)))) {
                continue;
            }
            if let Some(rec) = table_of(e, Some(doc)) {
                out.push(Found { ent: e.clone(), space: s, rec });
            }
        }
    }
    out
}

/// `findTable(doc, id)`: the first space (the open one, the model, the layouts) that has the object; None when it is not a table.
pub fn find_table(doc: &Doc, id: u64) -> Option<Found> {
    let mut order = vec![doc.space];
    order.extend(spaces_of(doc));
    for s in order {
        if let Some(e) = doc.get_in(s, id) {
            let rec = table_of(e, Some(doc))?;
            return Some(Found { ent: e.clone(), space: s, rec });
        }
    }
    None
}

/// `fieldOf(doc, ent)` as a closure over the drawing.
type FieldBox<'a> = Box<dyn Fn(&str, usize, usize) -> Result<String, ()> + 'a>;
fn field_of<'a>(doc: &'a Doc, ent: &'a Entity) -> Option<FieldBox<'a>> {
    let f = field_fn()?;
    Some(Box::new(move |t: &str, r: usize, c: usize| f(doc, t, ent, r, c)))
}

fn block_of(name: &str, ents: &[Value]) -> Block {
    Block::new(name, cc_geom::P2::new(0.0, 0.0), ents.iter().map(Entity::from_value).collect())
}

/// `writeTable(doc, ent, map, rec)`, inside a change: pack `rec` onto the reference and (re)draw its block. → the reference as it
/// is now, or None (too big).
pub fn write_table(doc: &mut Doc, ent: &Entity, space: SpaceId, rec: &Rec) -> Result<Option<Entity>, DocError> {
    let Some(pieces) = tables::pack(rec) else { return Ok(None) };
    let mut name = block_name(ent).to_string();
    let has = doc.blocks.contains_key(name.as_str());
    if name.is_empty() || !is_table_block_name(&name) || doc.block_uses(&name) > usize::from(has) {
        name = free_block(&|n| doc.blocks.contains_key(n), None);
    }
    let mut upd = with_piece0(ent, &pieces);
    if let Geo::Insert(i) = &mut upd.geo {
        i.block.clone_from(&name);
    }
    let Some(id) = ent.id else { return Ok(None) };
    let Some(next) = doc.update_in(id, upd, space)? else { return Ok(None) };
    let ents = {
        let f = field_of(doc, &next);
        table_entities(rec, f.as_deref(), Some(&pieces))
    };
    doc.define_block(&block_of(&name, &ents))?;
    Ok(Some(next))
}

/// `addTable(doc, rec, at, { rot, layer, label })`: a new table with its top left corner at `at` in the open space. → the reference.
pub fn add_table(doc: &mut Doc, rec: &Value, at: P2, rot: f64, layer: Option<&str>, label: &str) -> Result<Option<Entity>, DocError> {
    let Some(clean) = tables::clean_table(rec) else { return Ok(None) };
    if tables::pack(&clean).is_none() {
        return Ok(None);
    }
    doc.change(label, |d| {
        let name = free_block(&|n| d.blocks.contains_key(n), None);
        d.define_block(&block_of(&name, &[]))?;
        let layer = match layer.filter(|l| !l.is_empty()) {
            Some(l) => l.to_string(),
            None => layer_for_new(d, Some("table"), None),
        };
        let ent = d.add(Entity::from_value(
            &json!({ "type": "insert", "block": name, "x": at.x, "y": at.y, "sx": 1, "sy": 1, "rot": rot, "layer": layer }),
        ))?;
        let space = d.space;
        write_table(d, &ent, space, &clean)
    })
}

/// `setTable(doc, id, rec, label)`: replace a table's record (one undo step).
pub fn set_table(doc: &mut Doc, id: u64, rec: &Value, label: &str) -> Result<Option<Entity>, DocError> {
    let Some(clean) = tables::clean_table(rec) else { return Ok(None) };
    doc.change(label, |d| match find_table(d, id) {
        Some(t) => write_table(d, &t.ent, t.space, &clean),
        None => Ok(None),
    })
}

/// `editTable(doc, id, fn, label)`: edit a table with a function of its record. → the reference, or None when there is no such
/// table or `f` gives None.
pub fn edit_table(doc: &mut Doc, id: u64, f: impl FnOnce(&Rec) -> Option<Rec>, label: &str) -> Result<Option<Entity>, DocError> {
    let Some(t) = find_table(doc, id) else { return Ok(None) };
    match f(&t.rec) {
        Some(next) => set_table(doc, id, &next.to_value(), label),
        None => Ok(None),
    }
}

/// `refreshTables(doc, { all })`: redraw the tables whose cells hold fields. → how many changed.
pub fn refresh_tables(doc: &mut Doc, all: bool) -> Result<usize, DocError> {
    let list: Vec<Found> = tables_of(doc)
        .into_iter()
        .filter(|t| all || js::json_stringify(&Value::Array(t.rec.cells.iter().map(|r| Value::Array(r.clone())).collect())).contains("%<"))
        .collect();
    if list.is_empty() {
        return Ok(0);
    }
    doc.change("UPDATEFIELD", |d| {
        let mut n = 0;
        for t in &list {
            let Some(pieces) = tables::pack(&t.rec) else { continue };
            let ents = {
                let f = field_of(d, &t.ent);
                table_entities(&t.rec, f.as_deref(), Some(&pieces))
            };
            let name = block_name(&t.ent);
            let own = d.blocks.get(name).is_some_and(|blk| {
                is_table_block_name(name) && table_drawn_by_us(blk) && {
                    let have: Vec<Value> = blk.entities.iter().map(|e| Value::Object(e.to_obj())).collect();
                    let want: Vec<Value> = ents.iter().map(|v| Value::Object(Entity::from_value(v).to_obj())).collect();
                    have == want
                }
            });
            if own {
                continue;
            }
            let ent = d.get_in(t.space, t.ent.id.unwrap_or(0)).cloned().unwrap_or_else(|| t.ent.clone());
            if write_table(d, &ent, t.space, &t.rec)?.is_some() {
                n += 1;
            }
        }
        Ok(n)
    })
}

/// What [`adopt_file_table`] gives back for a reference the readers marked with `_tblFile`.
#[derive(Clone, Debug)]
pub struct Adopted {
    /// the reference as it is now (`_tblFile` taken off)
    pub ent: Entity,
    /// a block CadCraft draws the table with: its name and objects
    pub block: Option<(String, Vec<Value>)>,
    /// does it count (`adoptFileTables` returns how many)?
    pub counted: bool,
}

/// One reference of `adoptFileTables(doc)`: a table another program wrote gets the packed record. The block the file drew the table
/// with stays; a table too big for one piece is redrawn by CadCraft (its pieces need its block). `has_block(name)` and `free(taken)`
/// stand for the drawing's blocks. None: the reference has no `_tblFile`.
pub fn adopt_file_table(
    e: &Entity,
    doc_blocks: &dyn Fn(&str) -> bool,
    own_doc: Option<&Doc>,
    plain_free: &dyn Fn() -> String,
) -> Option<Adopted> {
    if !is_insert(e) || !js::truthy(e.extra.get("_tblFile")) {
        return None;
    }
    let rec = e.extra.get("_tblFile").and_then(tables::clean_table);
    let mut out = e.clone();
    out.extra.remove("_tblFile");
    let own = if js::truthy(e.extra.get("xd").and_then(|x| x.get(TABLE_APP))) { table_of(&out, own_doc) } else { None };
    if let (Some(own), Some(rec)) = (&own, &rec)
        && crate::tables_rec::same_shown(own, rec)
    {
        out.extra.remove("_dwg");
        return Some(Adopted { ent: out, block: None, counted: true });
    }
    let pieces = rec.as_ref().and_then(tables::pack);
    let mut block = None;
    let mut counted = false;
    if let (Some(pieces), Some(rec)) = (&pieces, &rec) {
        out = with_piece0_keep(&out, pieces);
        if pieces.len() > 1 || !doc_blocks(block_name(e)) {
            let name = plain_free();
            block = Some((name.clone(), table_entities(rec, None, Some(pieces))));
            if let Geo::Insert(i) = &mut out.geo {
                i.block = name;
            }
            out.extra.remove("_dwg");
        }
        counted = true;
    } else if js::truthy(out.extra.get("xd").and_then(|x| x.get(TABLE_APP))) {
        let mut xd: Map<String, Value> = out.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
        xd.remove(TABLE_APP);
        if xd.is_empty() {
            out.extra.remove("xd");
        } else {
            out.extra.insert("xd".into(), Value::Object(xd));
        }
    }
    Some(Adopted { ent: out, block, counted })
}
/// `out.xd = { ...(e.xd || {}), [TABLE_APP]: pieces[0] }`, the rest of the reference as it is (`_dwg` stays until decided).
fn with_piece0_keep(e: &Entity, pieces: &[Vec<String>]) -> Entity {
    let mut out = e.clone();
    let mut xd: Map<String, Value> = e.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
    let items: Vec<Value> = pieces.first().map(|p| p.iter().map(|s| json!([1000, s])).collect()).unwrap_or_default();
    xd.insert(TABLE_APP.to_string(), Value::Array(items));
    out.extra.insert("xd".into(), Value::Object(xd));
    out
}

/// `dwgTableEntity(doc, e, objects)` (dwg-save.js): this reference as a real table object (ACAD_TABLE), or None when it is not a
/// table or a table object cannot say it (mirrored or stretched unevenly: a table has one scale). The table's style object goes
/// into `objects` (once per style: `cc_key` is the JavaScript's hidden `ccKey`, kept in `keys` beside it).
pub fn dwg_table_entity(doc: &Doc, e: &Entity, objects: &mut Vec<Value>, keys: &mut Vec<Option<String>>) -> Option<Value> {
    let rec = table_of(e, Some(doc))?;
    if !doc.blocks.contains_key(block_name(e)) {
        return None;
    }
    let (sx, sy, rot) = match &e.geo {
        Geo::Insert(i) => (i.sx.unwrap_or(1.0), i.sy.unwrap_or(1.0), i.rot),
        _ => return None,
    };
    if (sx - sy).abs() > 1e-9 * 1.0_f64.max(sx.abs()) || sx.is_nan() || sx <= 0.0 {
        return None;
    }
    let rec_json = js::json_stringify(&rec.to_value());
    let dwg = e.extra.get("_dwg").filter(|d| {
        d.get("type").and_then(Value::as_str) == Some("ACAD_TABLE")
            && d.get("sig").and_then(Value::as_str) == Some(tables_cad::fnv(&rec_json).as_str())
    });
    let kept = dwg.and_then(|d| d.get("src"));
    let f = field_of(doc, e);
    let mut table = match kept.and_then(|k| k.get("table")) {
        Some(t) => t.clone(),
        None => tables::to_file_table(&rec, &Eval { field: f.as_deref(), measure: None }, None),
    };
    let so = match kept.and_then(|k| k.get("style")).filter(|s| js::truthy(Some(s))) {
        Some(s) => s.clone(),
        None => tables_cad::style_object(&rec.style.to_value()),
    };
    let key = js::json_stringify(&so);
    let pos = objects
        .iter()
        .zip(keys.iter())
        .position(|(o, k)| o.get("type").and_then(Value::as_str) == Some("TABLESTYLE") && k.as_deref() == Some(key.as_str()));
    let have = match pos {
        Some(i) => objects.get(i).cloned().unwrap_or(Value::Null),
        None => {
            let mut h = so.clone();
            if let Some(o) = h.as_object_mut() {
                o.insert("handle".into(), json!(format!("CC{:X}", 0x7D00_0000_usize.saturating_add(objects.len()))));
            }
            objects.push(h.clone());
            keys.push(Some(key));
            h
        }
    };
    if let Some(t) = table.as_object_mut() {
        t.insert("style".into(), have.get("handle").cloned().unwrap_or(Value::Null));
        t.insert("styleName".into(), have.get("name").cloned().unwrap_or(Value::Null));
    }
    let rot = rot.filter(|r| *r != 0.0 && !r.is_nan()).unwrap_or(0.0);
    Some(json!({ "type": "ACAD_TABLE", "scale": { "x": sx, "y": sx, "z": sx }, "rotation": rot, "extrusion": { "x": 0, "y": 0, "z": 1 },
                 "horizDir": { "x": rot.cos(), "y": rot.sin(), "z": 0 }, "block": block_name(e), "table": table }))
}

/// `tablesHook(doc, ops)`: (1) a reference given a new record (`_tbl`) is packed and its block redrawn; (2) the pieces of a record
/// that end up on loose objects (EXPLODE) are taken off; (3) an erased table's block goes with it. Runs inside the change.
pub fn tables_hook(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    for op in ops {
        let Some(cur) = doc.get_in(op.space, op.id).cloned() else { continue };
        if op.after.is_none() {
            continue;
        }
        if is_insert(&cur) && js::truthy(cur.extra.get("_tbl")) {
            match cur.extra.get("_tbl").and_then(tables::clean_table) {
                Some(rec) => {
                    write_table(doc, &cur, op.space, &rec)?;
                }
                None => {
                    let mut c = cur.clone();
                    c.extra.remove("_tbl");
                    doc.update_in(op.id, c, op.space)?;
                }
            }
        } else if !is_insert(&cur) && js::truthy(cur.extra.get("xd").and_then(|x| x.get(TABLE_APP))) && op.before.is_none() {
            let mut xd: Map<String, Value> = cur.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
            xd.remove(TABLE_APP);
            let mut c = cur.clone();
            if xd.is_empty() {
                c.extra.remove("xd");
            } else {
                c.extra.insert("xd".into(), Value::Object(xd));
            }
            doc.update_in(op.id, c, op.space)?;
        }
    }
    for op in ops {
        let Some(before) = op.before.as_ref().filter(|_| op.after.is_none()) else { continue };
        if !js::truthy(before.extra.get("xd").and_then(|x| x.get(TABLE_APP))) || !is_insert(before) {
            continue;
        }
        let name = block_name(before).to_string();
        if !name.is_empty()
            && is_table_block_name(&name)
            && doc.block_uses(&name) == 0
            && doc.blocks.get(name.as_str()).is_some_and(table_drawn_by_us)
        {
            doc.remove_block(&name)?;
        }
    }
    Ok(())
}

/// `installTablesHook(Doc)`: tables-cmd.js calls it; the pass then runs inside every change.
pub fn install() {
    cc_cad::doc::install_op_hook(tables_hook);
}

/// The text width the layout of a placed table uses (`measure`), for callers that lay a table out themselves.
pub fn text_measure(s: &str, h: f64) -> f64 {
    measure(s, h)
}

/// `tableShown(doc, e)` of a reference in the drawing (fields and formulas worked out), or None when it is not a table.
pub fn table_shown_of(doc: &Doc, e: &Entity) -> Option<Vec<Vec<String>>> {
    let rec = table_of(e, Some(doc))?;
    let f = field_of(doc, e);
    Some(crate::tables_rec::table_shown(&rec, f.as_deref()))
}
/// `cellAtPoint(doc, e, p)` for a reference in the drawing.
pub fn cell_at_point_of(doc: &Doc, e: &Entity, p: P2) -> Option<(usize, usize)> {
    let rec = table_of(e, Some(doc))?;
    let f = field_of(doc, e);
    crate::tables_rec::cell_at_point(&rec, e, p, f.as_deref())
}
