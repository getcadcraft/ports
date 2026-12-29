//! bomzones-cad.js (CadCraft 0.17.0): CadCraft's side of bills of materials by zone. The engine is `cc_cad_geom::bomzones` (the
//! reference's bomzones/bomzones.js); this maps the drawing's objects to its items and its lines and texts back to a block.
//!
//! What is in the drawing: a ZONE is a closed polyline on layer `BOM-ZONES` carrying `{ role: 'zone', id, name }`; its NAME a text on
//! that layer above the zone's top left corner `{ role: 'label', zone }`; a TABLE a reference to its own block `CC-BOM-<id>` with
//! `{ role: 'table', table }`. Each record rides as extension data of the application `CADCRAFT_BOM` (`e.xd`).
//!
//! Counting rule: a block reference counts in the zone that holds its INSERTION POINT; any other counted object whole in the zone that
//! holds the MIDDLE OF ITS EXTENTS. `bom_hook` is `bomHook`, the live pass inside every change; the host installs it (`Doc.editHooks.add`) with its catalog lookup.
#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
#![allow(clippy::too_many_arguments)]
use cc_cad::doc::{Block, Doc, DocError, EntOp, MODEL, SpaceId};
use cc_cad::entity::{Entity, Geo, Obj};
use cc_cad::i18n::{Lookup, t};
use cc_cad::js;
use cc_cad_geom::bomzones::{self as bz, BuildOpts, Built, Item, MAX_NAME, Table};
use cc_cad_geom::edit::{curve_length, entity_area};
use cc_cad_geom::geom::text_width;
use cc_cad_geom::pick::{entity_bounds, valid_bounds};
use cc_geom::P2;
use serde_json::{Value, json};

pub const BOM_APP: &str = "CADCRAFT_BOM";
pub const ZONE_LAYER: &str = "BOM-ZONES";
pub const TABLE_BLOCK: &str = "CC-BOM-";
const COUNTED: [&str; 7] = ["line", "arc", "circle", "poly", "ellipse", "spline", "hatch"];

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
/// `cleanName(s)`
pub fn clean_name(s: &str) -> String {
    let flat: String = s.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect();
    js::slice16(js::trim(&flat), MAX_NAME)
}

/// A record an entity carries.
#[derive(Clone, Debug, PartialEq)]
pub enum Rec {
    Zone { id: String, name: String },
    Label { zone: String },
    Table(Table),
}
impl Rec {
    /// The record as the JS object that is packed.
    pub fn to_value(&self) -> Value {
        match self {
            Rec::Zone { id, name } => json!({ "role": "zone", "id": id, "name": name }),
            Rec::Label { zone } => json!({ "role": "label", "zone": zone }),
            Rec::Table(t) => json!({ "role": "table", "table": t.to_value() }),
        }
    }
}

fn read_record(items: &[Value]) -> Option<Rec> {
    let strs: Vec<String> = items
        .iter()
        .filter(|x| x.as_array().is_some_and(|a| a.first().is_some_and(|c| js::to_number(c) == 1000.0)))
        .map(|x| match x.get(1) {
            None | Some(Value::Null) => String::new(),
            Some(v) => js::to_js_string(v),
        })
        .collect();
    let o = bz::unpack(&strs)?;
    let s = |k: &str| match o.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    };
    match o.get("role").and_then(Value::as_str) {
        Some("zone") if id_ok(&s("id")) => {
            let name = clean_name(&s("name"));
            Some(Rec::Zone { name: if name.is_empty() { s("id") } else { name }, id: s("id") })
        }
        Some("label") if id_ok(&s("zone")) => Some(Rec::Label { zone: s("zone") }),
        Some("table") => bz::clean_table(o.get("table").unwrap_or(&Value::Null)).map(Rec::Table),
        _ => None,
    }
}
/// `bomOf(e)`: the record an entity carries (a file is untrusted: cleaned), or None. A zone must be a closed polyline, a name a text,
/// a table a block reference.
pub fn bom_of(e: &Entity) -> Option<Rec> {
    let items = e.extra.get("xd")?.get(BOM_APP)?.as_array()?;
    let r = read_record(items)?;
    match (&r, &e.geo) {
        (Rec::Zone { .. }, Geo::Poly(p)) if p.is_closed() && p.pts.len() >= 2 => Some(r),
        (Rec::Label { .. }, Geo::Text(_)) => Some(r),
        (Rec::Table(_), Geo::Insert(_)) => Some(r),
        _ => None,
    }
}
/// `withBom(e, rec)`: the entity with the record packed into its extension data.
pub fn with_bom(e: &Entity, rec: &Rec) -> Result<Entity, DocError> {
    // The JS hands `packTable` the whole record `{ role, table }`, so its fall-backs (drop the remarks, then the numbers) act on
    // keys that record does not have and never make it smaller: a record that does not fit fails, whatever its remarks.
    let strs = bz::pack(&rec.to_value()).ok_or_else(|| DocError::Failed("Cannot read properties of null (reading 'map')".into()))?;
    let mut xd: Obj = e.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
    xd.insert(BOM_APP.into(), Value::Array(strs.into_iter().map(|s| json!([1000, s])).collect()));
    let mut out = e.clone();
    out.extra.insert("xd".into(), Value::Object(xd));
    Ok(out)
}

/// One zone, name or table found in the drawing, with the space it is in.
#[derive(Clone, Debug)]
pub struct Found<T> {
    pub what: T,
    pub ent: Entity,
    pub space: SpaceId,
}
/// What `bomScan` answers.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    /// (id, name)
    pub zones: Vec<Found<(String, String)>>,
    /// the zone id
    pub labels: Vec<Found<String>>,
    pub tables: Vec<Found<Table>>,
}
/// `bomScan(doc)`: every zone, zone name and table of the drawing.
pub fn bom_scan(doc: &Doc) -> Scan {
    let mut out = Scan::default();
    let spaces: Vec<SpaceId> = std::iter::once(MODEL).chain(doc.layouts.iter().map(|l| l.space)).collect();
    for space in spaces {
        for e in doc.space_entities(space) {
            if e.extra.get("xd").is_none() {
                continue;
            }
            match bom_of(e) {
                Some(Rec::Zone { id, name }) => out.zones.push(Found { what: (id, name), ent: e.clone(), space }),
                Some(Rec::Label { zone }) => out.labels.push(Found { what: zone, ent: e.clone(), space }),
                Some(Rec::Table(t)) => out.tables.push(Found { what: t, ent: e.clone(), space }),
                None => {}
            }
        }
    }
    out
}
fn free_id(used: &[String], stem: &str) -> String {
    let mut i = 1u64;
    loop {
        let id = format!("{stem}{i}");
        if !used.contains(&id) {
            return id;
        }
        i += 1;
    }
}
/// `zonePoly(ent)`
pub fn zone_poly(ent: &Entity) -> Option<Vec<P2>> {
    cc_cad_geom::edit::path_of(ent).map(|p| p.0)
}

// ---------------------------------------------------------------------------- the drawing's objects as items

fn type_of(e: &Entity) -> String {
    match e.geo.type_name() {
        Some(t) => t.to_string(),
        None => e.extra.get("type").and_then(Value::as_str).unwrap_or("").to_string(),
    }
}
/// `itemsOf(doc, map, table)`
pub fn items_of(doc: &Doc, space: SpaceId, table: &Table) -> Vec<Item> {
    let mut out = Vec::new();
    for e in doc.space_entities(space) {
        if e.extra.get("xd").and_then(|x| x.get(BOM_APP)).is_some_and(|v| js::truthy(Some(v))) {
            continue;
        }
        let layer = e.layer.clone().unwrap_or_default();
        let id = e.id.unwrap_or(0);
        if let Geo::Insert(ins) = &e.geo {
            if !table.blocks || ins.block.is_empty() || ins.block.starts_with('*') || ins.block.starts_with(TABLE_BLOCK) {
                continue;
            }
            let mut attrs: Vec<(String, String)> = Vec::new();
            for r in crate::cmd::inquiry::attr_rows(e, doc.blocks.get(&ins.block)) {
                match attrs.iter_mut().find(|a| a.0 == r.tag) {
                    Some(slot) => slot.1 = r.value,
                    None => attrs.push((r.tag, r.value)),
                }
            }
            out.push(Item {
                id,
                kind: "block".into(),
                name: ins.block.clone(),
                layer,
                x: ins.x,
                y: ins.y,
                attrs,
                length: None,
                area: None,
            });
        } else if table.objects && COUNTED.contains(&type_of(e).as_str()) && layer != ZONE_LAYER {
            let b = entity_bounds(e, Some(&doc.blocks));
            if !valid_bounds(&b) {
                continue;
            }
            let m = entity_area(e);
            let closed = m.is_some_and(|m| m.2 != "open");
            let length = if type_of(e) == "hatch" { None } else { curve_length(e).or(m.map(|m| m.1)) };
            out.push(Item {
                id,
                kind: "object".into(),
                name: String::new(),
                layer,
                x: (b.min_x + b.max_x) / 2.0,
                y: (b.min_y + b.max_y) / 2.0,
                attrs: Vec::new(),
                length: length.filter(|l| l.is_finite()),
                area: m.filter(|m| closed && m.0.is_finite()).map(|m| m.0),
            });
        }
    }
    out
}

fn labels_of(lk: Lookup, title: String) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = ["item", "qty", "name", "layer", "length", "area", "remarks"]
        .iter()
        .map(|k| (k.to_string(), t(lk, &format!("bom.col.{k}"), &[])))
        .collect();
    v.push(("total".into(), t(lk, "bom.total", &[])));
    v.push(("varies".into(), t(lk, "bom.varies", &[])));
    v.push(("objects".into(), t(lk, "bom.objects", &[("layer", "{layer}".to_string())])));
    v.push(("title".into(), title));
    v
}

/// A table worked out from the drawing now.
pub struct Computed {
    /// with any new attribute columns
    pub table: Table,
    pub result: Option<Built>,
    pub zone: Option<(String, String)>,
    /// its zone is gone
    pub lost: bool,
    pub items: Vec<Item>,
}
/// `compute(doc, reg, def)`
pub fn compute(doc: &Doc, lk: Lookup, reg: &Scan, def: &Table) -> Computed {
    let zone = if def.zone.is_empty() { None } else { reg.zones.iter().find(|z| z.what.0 == def.zone) };
    if !def.zone.is_empty() && zone.is_none() {
        return Computed { table: def.clone(), result: None, zone: None, lost: true, items: Vec::new() };
    }
    let poly = zone.and_then(|z| zone_poly(&z.ent));
    let items = bz::collect(&items_of(doc, zone.map_or(MODEL, |z| z.space), def), poly.as_deref());
    let table = bz::sync_columns(def, &items, 6);
    let dec =
        doc.meta.get("luprec").and_then(Value::as_f64).filter(|p| p.fract() == 0.0 && (0.0..=8.0).contains(p)).map_or(2, |p| p as usize);
    let num = move |v: f64| bz::plain(v, dec);
    let title = match zone {
        Some(z) => t(lk, "bom.title.zone", &[("name", z.what.1.clone())]),
        None => t(lk, "bom.title.all", &[]),
    };
    let result =
        bz::build_table(&table, &items, &BuildOpts { labels: labels_of(lk, title), fmt_length: &num, fmt_area: &num, attr_label: None });
    Computed { table, result: Some(result), zone: zone.map(|z| z.what.clone()), lost: false, items }
}

/// `blockFor(id, result, h)`
pub fn block_for(id: &str, result: &Built, h: f64) -> Block {
    let meas = |s: &str, hh: f64| {
        let tx =
            cc_cad::entity::Text { x: 0.0, y: 0.0, h: hh, s: String::new(), rot: None, ha: None, va: None, wf: None, ww: None, ls: None };
        text_width(s, &tx)
    };
    let g = bz::layout_table(result, h, Some(&meas));
    let mut ents: Vec<Entity> = g
        .lines
        .iter()
        .map(|l| {
            Entity::from_value(&json!({ "type": "line", "layer": "0", "color": null, "x1": l.x1, "y1": l.y1, "x2": l.x2, "y2": l.y2 }))
        })
        .collect();
    ents.extend(g.texts.iter().map(|x| Entity::from_value(&json!({ "type": "text", "layer": "0", "color": null, "x": x.x, "y": x.y, "h": x.h, "s": x.s, "ha": x.align, "va": "baseline", "rot": 0 }))));
    Block::new(&format!("{TABLE_BLOCK}{id}"), P2::new(0.0, 0.0), ents)
}

fn same_record(a: &Table, b: &Table) -> bool {
    js::json_stringify(&a.to_value()) == js::json_stringify(&b.to_value())
}
fn ents_json(b: &Block) -> String {
    js::json_stringify(&Value::Array(b.entities.iter().map(Entity::to_value).collect()))
}
fn set_block(e: &Entity, name: &str) -> Entity {
    let mut out = e.clone();
    if let Geo::Insert(i) = &mut out.geo {
        i.block = name.to_string();
    }
    out
}
fn upd(doc: &mut Doc, f: &Found<Table>, e: Entity) -> Result<Entity, DocError> {
    Ok(doc.update_in(f.ent.id.unwrap_or(0), e, f.space)?.unwrap_or_else(|| f.ent.clone()))
}

/// `refreshTable(doc, reg, tbl, { force })`: redraw one table from the drawing (inside a change). → true when its block or its record changed.
pub fn refresh_table(doc: &mut Doc, lk: Lookup, reg: &Scan, tbl: &mut Found<Table>, force: bool) -> Result<bool, DocError> {
    let def = tbl.what.clone();
    let name = format!("{TABLE_BLOCK}{}", def.id);
    if def.frozen && !force && doc.blocks.contains_key(&name) {
        return Ok(false);
    }
    let c = compute(doc, lk, reg, &def);
    let Some(result) = c.result.as_ref().filter(|_| !c.lost) else {
        // its zone is gone: the table stays as it was (BOMEDIT gives it another zone)
        if !doc.blocks.contains_key(&name) {
            let note = Entity::from_value(
                &json!({ "type": "text", "layer": "0", "color": null, "x": 0, "y": -def.h * 1.5, "h": def.h, "s": t(lk, "bom.lost", &[]), "ha": "left", "va": "baseline", "rot": 0 }),
            );
            doc.define_block(&Block::new(&name, P2::new(0.0, 0.0), vec![note]))?;
        }
        return Ok(false);
    };
    let next = Table { nums: result.nums.clone(), next: result.next, ..c.table.clone() };
    let mut changed = false;
    if !same_record(&next, &def) {
        let e = with_bom(&tbl.ent, &Rec::Table(next.clone()))?;
        let stored = upd(doc, tbl, e)?;
        tbl.ent = stored;
        tbl.what = next;
        changed = true;
    }
    let blk = block_for(&def.id, result, def.h);
    if doc.blocks.get(&name).is_none_or(|old| ents_json(old) != ents_json(&blk)) {
        doc.define_block(&blk)?;
        changed = true;
    }
    if !matches!(&tbl.ent.geo, Geo::Insert(i) if i.block == name) {
        let stored = upd(doc, tbl, set_block(&tbl.ent, &name))?;
        tbl.ent = stored;
        changed = true;
    }
    Ok(changed)
}

// ---------------------------------------------------------------------------- zones and their names

fn ensure_zone_layer(doc: &mut Doc) {
    if !doc.layers.contains_key(ZONE_LAYER) {
        doc.add_layer(&json!({ "name": ZONE_LAYER, "color": 8, "plot": false, "linetype": "DASHED" }));
    }
}
/// `labelAt(ent, h)`
pub fn label_at(ent: &Entity, h: f64) -> P2 {
    let b = entity_bounds(ent, None);
    P2::new(b.min_x, b.max_y + h * 0.5)
}
fn add_label(doc: &mut Doc, zone_id: &str, zone_name: &str, zone_ent: &Entity, space: SpaceId, h: f64) -> Result<Entity, DocError> {
    let p = label_at(zone_ent, h);
    let e = Entity::from_value(
        &json!({ "type": "text", "layer": ZONE_LAYER, "x": p.x, "y": p.y, "h": h, "s": zone_name, "ha": "left", "va": "baseline", "rot": 0 }),
    );
    doc.add_in(with_bom(&e, &Rec::Label { zone: zone_id.to_string() })?, space)
}
fn text_h(doc: &Doc, h: Option<f64>) -> f64 {
    match h {
        Some(h) if h > 0.0 => h,
        _ => {
            let c = doc.current.text_height;
            if c != 0.0 && !c.is_nan() { c } else { 2.5 }
        }
    }
}

/// `addZone(doc, pts, name, { h })`: a new zone from its corners (x, y, bulge) in the open space. → its id
pub fn add_zone(doc: &mut Doc, lk: Lookup, pts: &[(f64, f64, f64)], name: &str, h: Option<f64>) -> Result<Option<String>, DocError> {
    if pts.len() < 2 {
        return Ok(None);
    }
    let name = name.to_string();
    doc.change("BOMZONE", |doc| {
        ensure_zone_layer(doc);
        let reg = bom_scan(doc);
        let used: Vec<String> = reg.zones.iter().map(|z| z.what.0.clone()).collect();
        let id = free_id(&used, "Z");
        let nm = {
            let n = clean_name(&name);
            if n.is_empty() { t(lk, "bom.zone.stem", &[("n", id.chars().skip(1).collect())]) } else { n }
        };
        let poly = Entity::from_value(&json!({ "type": "poly", "closed": true, "layer": ZONE_LAYER, "pts": pts.iter().map(|p| json!({ "x": p.0, "y": p.1, "b": if p.2.is_nan() { 0.0 } else { p.2 } })).collect::<Vec<_>>() }));
        let ent = doc.add(with_bom(&poly, &Rec::Zone { id: id.clone(), name: nm.clone() })?)?;
        let space = doc.space;
        let th = text_h(doc, h);
        add_label(doc, &id, &nm, &ent, space, th)?;
        Ok(Some(id))
    })
}

/// `renameZone(doc, id, name)`
pub fn rename_zone(doc: &mut Doc, id: &str, name: &str) -> Result<bool, DocError> {
    let nm = clean_name(name);
    if nm.is_empty() {
        return Ok(false);
    }
    doc.change("BOMZONE", |doc| {
        let reg = bom_scan(doc);
        let Some(z) = reg.zones.iter().find(|x| x.what.0 == id) else { return Ok(false) };
        if z.what.1 == nm {
            return Ok(false);
        }
        let e = with_bom(&z.ent, &Rec::Zone { id: id.to_string(), name: nm })?;
        doc.update_in(z.ent.id.unwrap_or(0), e, z.space)?;
        Ok(true)
    })
}

// ---------------------------------------------------------------------------- tables

/// `addTable(doc, { zone, at, h })`: a table of a zone ('' = the whole drawing) with its top left corner at `at`. → its id
pub fn add_table(doc: &mut Doc, lk: Lookup, zone: &str, at: P2, h: Option<f64>) -> Result<String, DocError> {
    doc.change("BOMTABLE", |doc| {
        let reg = bom_scan(doc);
        let mut used: Vec<String> = reg.tables.iter().map(|x| x.what.id.clone()).collect();
        used.extend(doc.blocks.keys().filter_map(|n| n.strip_prefix(TABLE_BLOCK).map(str::to_string)));
        let id = free_id(&used, "T");
        let zone = if !zone.is_empty() && reg.zones.iter().any(|z| z.what.0 == zone) { zone } else { "" };
        let over = json!({ "id": id, "zone": zone, "h": text_h(doc, h) }).as_object().cloned().unwrap_or_default();
        let table = bz::default_table(&over).ok_or_else(|| DocError::Failed("table".into()))?;
        doc.define_block(&Block::new(&format!("{TABLE_BLOCK}{id}"), P2::new(0.0, 0.0), Vec::new()))?;
        let ins = Entity::from_value(
            &json!({ "type": "insert", "block": format!("{TABLE_BLOCK}{id}"), "x": at.x, "y": at.y, "sx": 1, "sy": 1, "rot": 0 }),
        );
        let ent = doc.add(with_bom(&ins, &Rec::Table(table.clone()))?)?;
        let space = doc.space;
        refresh_table(doc, lk, &reg, &mut Found { what: table, ent, space }, true)?;
        Ok(id)
    })
}

/// `setTable(doc, id, patch, label)`: change a table's settings (a function of the record's value) and redraw it: one undo step.
pub fn set_table(doc: &mut Doc, lk: Lookup, id: &str, label: &str, patch: &dyn Fn(&Table) -> Value) -> Result<bool, DocError> {
    doc.change(label, |doc| {
        let reg = bom_scan(doc);
        let Some(found) = reg.tables.iter().find(|x| x.what.id == id) else { return Ok(false) };
        let mut raw = patch(&found.what);
        if let Some(o) = raw.as_object_mut() {
            o.insert("id".into(), Value::String(id.to_string()));
        }
        let Some(next) = bz::clean_table(&raw) else { return Ok(false) };
        let mut tbl = found.clone();
        let e = with_bom(&tbl.ent, &Rec::Table(next.clone()))?;
        tbl.ent = upd(doc, &tbl, e)?;
        tbl.what = next;
        refresh_table(doc, lk, &reg, &mut tbl, true)?;
        Ok(true)
    })
}

/// `renumberTable(doc, id)`: item numbers 1…n in the order the table shows now.
pub fn renumber_table(doc: &mut Doc, lk: Lookup, id: &str) -> Result<bool, DocError> {
    doc.change("BOMEDIT", |doc| {
        let reg = bom_scan(doc);
        let Some(found) = reg.tables.iter().find(|x| x.what.id == id) else { return Ok(false) };
        let c = compute(doc, lk, &reg, &found.what);
        if c.lost {
            return Ok(false);
        }
        let mut rows = bz::group_rows(&c.items, &c.table);
        let (nums, next) = bz::renumber(&mut rows, &c.table);
        let next = Table { nums, next, ..c.table };
        let mut tbl = found.clone();
        let e = with_bom(&tbl.ent, &Rec::Table(next.clone()))?;
        tbl.ent = upd(doc, &tbl, e)?;
        tbl.what = next;
        refresh_table(doc, lk, &reg, &mut tbl, true)?;
        Ok(true)
    })
}

/// `updateTables(doc, ids)`: update now: every table (or the ones named), frozen ones too. → how many changed
pub fn update_tables(doc: &mut Doc, lk: Lookup, ids: Option<&[String]>) -> Result<usize, DocError> {
    doc.change("BOMUPDATE", |doc| {
        let reg = bom_scan(doc);
        let mut n = 0;
        for found in &reg.tables {
            if ids.is_none_or(|l| l.contains(&found.what.id)) {
                let mut tbl = found.clone();
                if refresh_table(doc, lk, &reg, &mut tbl, true)? {
                    n += 1;
                }
            }
        }
        Ok(n)
    })
}

/// One table as the dialog and the CSV need it.
pub struct TableView {
    pub id: String,
    pub ent: Entity,
    pub table: Table,
    pub result: Option<Built>,
    pub zone: Option<(String, String)>,
    pub lost: bool,
    pub zones: Vec<(String, String)>,
}
/// `tableView(doc, id)`
pub fn table_view(doc: &Doc, lk: Lookup, id: &str) -> Option<TableView> {
    let reg = bom_scan(doc);
    let tbl = reg.tables.iter().find(|x| x.what.id == id)?;
    let c = compute(doc, lk, &reg, &tbl.what);
    Some(TableView {
        id: id.to_string(),
        ent: tbl.ent.clone(),
        table: c.table,
        result: c.result,
        zone: c.zone,
        lost: c.lost,
        zones: reg.zones.iter().map(|z| z.what.clone()).collect(),
    })
}
/// `tableCsv(doc, id)`
pub fn table_csv(doc: &Doc, lk: Lookup, id: &str) -> Option<String> {
    table_view(doc, lk, id)?.result.as_ref().map(bz::to_csv)
}

// ---------------------------------------------------------------------------- live: inside every change

thread_local! {
    static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
struct Busy;
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.with(|b| b.set(false));
    }
}
fn upd_ent(doc: &mut Doc, old: &Entity, space: SpaceId, e: Entity) -> Result<(), DocError> {
    doc.update_in(old.id.unwrap_or(0), e, space)?;
    Ok(())
}
fn text_xy(e: &Entity) -> (f64, f64, f64, String) {
    match &e.geo {
        Geo::Text(t) => (t.x, t.y, t.h, t.s.clone()),
        _ => (f64::NAN, f64::NAN, f64::NAN, String::new()),
    }
}

/// `bomHook(doc, ops)` (`Doc.editHooks`): names follow their zones, copies get their own ids, and every table that is not frozen is
/// redrawn, inside the change that moved, added or erased something. `block_editing`: the block editor is open (`doc.blockEdit`:
/// nothing is done then). Differences: the ops a change gives here are the entity operations only (the JS also hands over block
/// operations, which alone start the pass there), and "the object is still the one this op left" (`map.get(id) !== op.after`) is
/// whether no later op of the change touched that object.
pub fn bom_hook(doc: &mut Doc, lk: Lookup, ops: &[EntOp], block_editing: bool) -> Result<(), DocError> {
    if BUSY.with(std::cell::Cell::get) || block_editing || ops.is_empty() {
        return Ok(());
    }
    let mut reg = bom_scan(doc);
    let carries = |e: &Option<Entity>| {
        e.as_ref().is_some_and(|e| e.extra.get("xd").is_some_and(|x| x.get(BOM_APP).is_some_and(|v| js::truthy(Some(v)))))
    };
    let gone: Vec<&EntOp> = ops.iter().filter(|o| o.before.is_some() && o.after.is_none() && carries(&o.before)).collect();
    if reg.zones.is_empty() && reg.tables.is_empty() && reg.labels.is_empty() && gone.is_empty() {
        return Ok(());
    }
    BUSY.with(|b| b.set(true));
    let _busy = Busy;
    let added: Vec<u64> = ops.iter().filter(|o| o.before.is_none()).filter_map(|o| o.after.as_ref().and_then(|a| a.id)).collect();
    let is_added = |e: &Entity| e.id.is_some_and(|i| added.contains(&i));
    // 1. a zone's name edited as text renames the zone
    for (i, op) in ops.iter().enumerate() {
        let (Some(before), Some(after)) = (&op.before, &op.after) else { continue };
        if !matches!(after.geo, Geo::Text(_)) || text_xy(after).3 == text_xy(before).3 {
            continue;
        }
        if ops.iter().skip(i + 1).any(|o| o.space == op.space && o.id == op.id) {
            continue;
        }
        let (Some(Rec::Label { zone }), Some(Rec::Label { .. })) = (bom_of(after), bom_of(before)) else { continue };
        let name = clean_name(&text_xy(after).3);
        if let Some(z) = reg.zones.iter().find(|x| x.what.0 == zone && x.space == op.space)
            && !name.is_empty()
            && name != z.what.1
        {
            let e = with_bom(&z.ent, &Rec::Zone { id: z.what.0.clone(), name })?;
            upd_ent(doc, &z.ent, z.space, e)?;
        }
    }
    // 2. copies (COPY, paste, MIRROR, ARRAY): a copied zone or table gets its own id; a table copied WITH its zone follows the copy
    reg = bom_scan(doc);
    let mut zones: Vec<&Found<(String, String)>> = reg.zones.iter().collect();
    zones.sort_by_key(|z| u8::from(is_added(&z.ent)));
    let mut zone_ids: Vec<String> = reg.zones.iter().map(|z| z.what.0.clone()).collect();
    let mut names: Vec<String> = reg.zones.iter().map(|z| z.what.1.clone()).collect();
    let (mut seen_z, mut remap, mut fresh): (Vec<String>, Vec<(String, String)>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    for z in zones {
        if !seen_z.contains(&z.what.0) {
            seen_z.push(z.what.0.clone());
            continue;
        }
        let id = free_id(&zone_ids, "Z");
        zone_ids.push(id.clone());
        let mut name = z.what.1.clone();
        let mut i = 2;
        while names.contains(&name) {
            name = format!("{} ({i})", js::slice16(&clean_name(&z.what.1), MAX_NAME - 6));
            i += 1;
        }
        names.push(name.clone());
        for l in &reg.labels {
            if l.what == z.what.0 && l.space == z.space && is_added(&l.ent) {
                doc.remove_in(l.ent.id.unwrap_or(0), l.space)?;
            }
        }
        let e = with_bom(&z.ent, &Rec::Zone { id: id.clone(), name })?;
        upd_ent(doc, &z.ent, z.space, e)?;
        if is_added(&z.ent) {
            remap.push((z.what.0.clone(), id.clone()));
        }
        fresh.push(id);
    }
    let mut table_ids: Vec<String> = reg.tables.iter().map(|x| x.what.id.clone()).collect();
    table_ids.extend(doc.blocks.keys().filter_map(|n| n.strip_prefix(TABLE_BLOCK).map(str::to_string)));
    let mut seen_t: Vec<String> = Vec::new();
    let mut tables: Vec<&Found<Table>> = reg.tables.iter().collect();
    tables.sort_by_key(|z| u8::from(is_added(&z.ent)));
    for tb in tables {
        if !seen_t.contains(&tb.what.id) {
            seen_t.push(tb.what.id.clone());
            continue;
        }
        let id = free_id(&table_ids, "T");
        table_ids.push(id.clone());
        let zone = match remap.iter().find(|r| r.0 == tb.what.zone) {
            Some(r) if is_added(&tb.ent) => r.1.clone(),
            _ => tb.what.zone.clone(),
        };
        let table = Table { id: id.clone(), zone, ..tb.what.clone() };
        let e = with_bom(&set_block(&tb.ent, &format!("{TABLE_BLOCK}{id}")), &Rec::Table(table))?;
        upd_ent(doc, &tb.ent, tb.space, e)?;
    }
    // 3. names: one per zone, above its top left corner; a name whose zone is gone goes too
    reg = bom_scan(doc);
    let mut named: Vec<String> = Vec::new();
    for l in &reg.labels {
        let zi = reg.zones.iter().position(|x| x.what.0 == l.what && x.space == l.space);
        let key = format!("{}\u{1}{}", l.what, zi.map_or(-1, |i| i as i64));
        let Some(z) = zi.and_then(|i| reg.zones.get(i)).filter(|_| !named.contains(&key)) else {
            doc.remove_in(l.ent.id.unwrap_or(0), l.space)?;
            continue;
        };
        named.push(key);
        let (lx, ly, lh, ls) = text_xy(&l.ent);
        let p = label_at(&z.ent, if lh != 0.0 && !lh.is_nan() { lh } else { 2.5 });
        if (lx - p.x).abs() > 1e-9 || (ly - p.y).abs() > 1e-9 || ls != z.what.1 {
            let mut e = l.ent.clone();
            if let Geo::Text(t) = &mut e.geo {
                t.x = p.x;
                t.y = p.y;
                t.s = z.what.1.clone();
            }
            upd_ent(doc, &l.ent, l.space, e)?;
        }
    }
    for z in &reg.zones {
        if fresh.contains(&z.what.0)
            && !reg.labels.iter().any(|l| l.what == z.what.0 && l.space == z.space && doc.get_in(z.space, l.ent.id.unwrap_or(0)).is_some())
        {
            let th = text_h(doc, None);
            add_label(doc, &z.what.0, &z.what.1, &z.ent, z.space, th)?;
        }
    }
    // 4. the tables
    reg = bom_scan(doc);
    for tb in &reg.tables {
        let force = is_added(&tb.ent) && !doc.blocks.contains_key(&format!("{TABLE_BLOCK}{}", tb.what.id));
        let mut t = tb.clone();
        refresh_table(doc, lk, &reg, &mut t, force)?;
    }
    // 5. an erased table's block goes with it
    for op in gone {
        let Some(Rec::Table(t)) = op.before.as_ref().and_then(bom_of) else { continue };
        let name = format!("{TABLE_BLOCK}{}", t.id);
        if doc.blocks.contains_key(&name) && !reg.tables.iter().any(|x| x.what.id == t.id) && doc.block_uses(&name) == 0 {
            doc.remove_block(&name)?;
        }
    }
    Ok(())
}
