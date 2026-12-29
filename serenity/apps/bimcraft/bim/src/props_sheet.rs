//! props-sheet.js — element properties out to a spreadsheet and back (MW.218), the half that reads: `propsTable` (one row per
//! element: GlobalId, Kind, Name, Mark, Type, Storey, then one `Set.Property` column per property found), `tableToCsv`,
//! `readPropsTable` (a CSV; a spreadsheet file waits, see below), `kindOfType`, `baseClass`, `kindsOf`. No DOM (the
//! JavaScript 0.17.0 `app/props-sheet.js`).
//!
//! Not ported here: `tableToXlsx` (needs `writeXlsx`, tables/xlsx.js, which is not in this crate), the `.xlsx` branch of
//! `readPropsTable` (needs `readXlsx`, interop/tabular.js: the input is refused with [`PropsErr::Xlsx`]), and `planChanges` /
//! `applyChanges` (they write through find-table-cells.js and tags.js, neither in the tree).

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::Id;

use crate::api::R;
use crate::draw::writer::W;
use crate::js::{locale_cmp, num_str, str_num};
use crate::qto::{Cell, table_csv};
use crate::wapi::{JV, Line, P};
use crate::work_status_read::read_csv;

pub const FIXED: [&str; 6] = ["GlobalId", "Kind", "Name", "Mark", "Type", "Storey"];
pub const MAX_COLUMNS: usize = 400;
pub const MAX_ELEMENTS: usize = 20000;
/// The tags property set (tags.js `TAGS_PSET`).
pub const TAGS_PSET: &str = "CadCraft_Tags";

/// Standard text properties offered as empty columns, so a first fire rating can be typed in (`OFFER`).
fn offer_of(class: &str) -> Option<(&'static str, [&'static str; 2])> {
    let set = match class {
        "IfcDoor" => "Pset_DoorCommon",
        "IfcWindow" => "Pset_WindowCommon",
        "IfcWall" => "Pset_WallCommon",
        "IfcSlab" => "Pset_SlabCommon",
        _ => return None,
    };
    Some((set, ["FireRating", "AcousticRating"]))
}

/// `SKIP_CLASS`: classes `kindsOf` leaves out.
fn skip_class(c: &str) -> bool {
    matches!(c, "IfcOpeningElement" | "IfcOpeningStandardCase" | "IfcVoidingFeature" | "IfcProjectionElement" | "IfcVirtualElement")
}

/// `baseClass(c)`: the class without its `StandardCase` / `ElementedCase` ending.
pub fn base_class(c: &str) -> String {
    for suffix in ["StandardCase", "ElementedCase"] {
        if let Some(s) = c.strip_suffix(suffix) {
            return s.to_string();
        }
    }
    c.to_string()
}

/// `isTextType(type)` (ifc-util.js).
fn is_text_type(t: &str) -> bool {
    matches!(t, "IFCDURATION" | "IFCTEXTDECORATION" | "IFCDESCRIPTIVEMEASURE")
}

/// `kindOfType(type)`: 'yes-no' | 'number' | 'text'.
pub fn kind_of_type(t: &str) -> &'static str {
    if t.contains("BOOLEAN") || t.contains("LOGICAL") {
        return "yes-no";
    }
    let numeric = ["REAL", "INTEGER", "MEASURE", "NUMERIC", "COUNT", "RATIO", "TIMESTAMP"].iter().any(|k| t.contains(k));
    if !is_text_type(t) && numeric { "number" } else { "text" }
}

fn is_internal(set: &str) -> bool {
    set.starts_with("CadCraft_") && set != TAGS_PSET
}

fn col_name(set: &str, prop: &str) -> String {
    format!("{set}.{prop}")
}

/// A cell of the table: text, a number, or a yes/no.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Text(String),
    Num(f64),
    Bool(bool),
}

impl Val {
    /// `cellText(v)`: TRUE / FALSE, else `String(v)`.
    pub fn cell_text(&self) -> String {
        match self {
            Val::Bool(true) => "TRUE".into(),
            Val::Bool(false) => "FALSE".into(),
            Val::Num(n) => num_str(*n),
            Val::Text(s) => s.clone(),
        }
    }
}

/// A property as the sheet sees it (`propOf`): `ro` is '' | 'quantity' | 'readonly'.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub name: String,
    pub value: Option<Val>,
    pub ty: String,
    pub ro: &'static str,
}

/// An element as the sheet reads it (`info`).
#[derive(Clone, Debug)]
pub struct Info {
    pub id: Id,
    pub cls: String,
    pub guid: String,
    pub name: String,
    pub mark: String,
    pub has_mark: bool,
    pub type_name: String,
    pub storey: String,
    /// 'Set.Property' in the order they were first met
    pub props: Vec<(String, PropCell)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropCell {
    pub set: String,
    pub prop: String,
    pub value: Option<Val>,
    pub ty: String,
    pub ro: &'static str,
    pub from_type: bool,
}

impl Info {
    pub fn prop(&self, key: &str) -> Option<&PropCell> {
        self.props.iter().find(|(k, _)| k == key).map(|(_, p)| p)
    }
}

/// The table `propsTable` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct PropsTable {
    pub head: Vec<String>,
    pub kinds: Vec<String>,
    pub rows: Vec<Vec<Val>>,
    pub left: Vec<String>,
    pub count: usize,
}

/// `textOf(v)`: '' for null, else `String(v.value ?? v)`.
fn text_of(v: &JV) -> String {
    match v {
        JV::Null => String::new(),
        JV::Derived => "[object Object]".into(),
        other => match other.val() {
            P::Null => "[object Object]".into(),
            p => p.string(),
        },
    }
}

fn val_of(v: &JV) -> Option<Val> {
    match v.val() {
        P::Null | P::Undef | P::Obj => None,
        P::Bool(b) => Some(Val::Bool(b)),
        P::Num(n) => Some(Val::Num(n)),
        p => Some(Val::Text(p.string())),
    }
}

/// `propOf(p, quantity)`.
fn prop_of(p: &Line, quantity: bool) -> Prop {
    let name = text_of(p.a("Name"));
    if quantity {
        let mut v: Option<&JV> = None;
        for k in ["LengthValue", "AreaValue", "VolumeValue", "CountValue", "WeightValue", "TimeValue"] {
            if let Some(x) = p.get(k) {
                if !matches!(x, JV::Null) {
                    v = Some(x);
                    break;
                }
            }
        }
        let value = v.map(|x| Val::Num(x.val().number()));
        return Prop { name, value, ty: "IFCREAL".into(), ro: "quantity" };
    }
    let Some(n) = p.get("NominalValue") else {
        let list = p.get("EnumerationValues").filter(|x| !matches!(x, JV::Null)).or_else(|| p.get("ListValues"));
        let value = match list {
            Some(JV::L(l)) => Some(Val::Text(l.iter().map(text_of).collect::<Vec<_>>().join(", "))),
            _ => None,
        };
        return Prop { name, value, ty: "IFCLABEL".into(), ro: "readonly" };
    };
    if matches!(n, JV::Null) {
        return Prop { name, value: None, ty: String::new(), ro: "" };
    }
    if let JV::L(l) = n {
        return Prop {
            name,
            value: Some(Val::Text(l.iter().map(text_of).collect::<Vec<_>>().join(", "))),
            ty: "IFCLABEL".into(),
            ro: "readonly",
        };
    }
    if let JV::T(t) = n {
        if let P::Arr(a) = &t.v {
            return Prop {
                name,
                value: Some(Val::Text(a.iter().map(|x| x.string()).collect::<Vec<_>>().join(", "))),
                ty: "IFCLABEL".into(),
                ro: "readonly",
            };
        }
    }
    let ty = match n.tname() {
        Some(t) if !t.is_empty() => t.to_uppercase(),
        _ => "IFCLABEL".to_string(),
    };
    let kind = kind_of_type(&ty);
    let raw = match n {
        JV::T(t) => match &t.v {
            P::Null | P::Undef => None,
            v => Some(v.clone()),
        },
        _ => None,
    };
    let value = match raw {
        None => None,
        Some(v) if kind == "yes-no" => match &v {
            P::Bool(true) => Some(Val::Bool(true)),
            P::Bool(false) => Some(Val::Bool(false)),
            P::Str(s) if s.lossy() == "T" || s.lossy() == ".T." => Some(Val::Bool(true)),
            P::Str(s) if s.lossy() == "F" || s.lossy() == ".F." => Some(Val::Bool(false)),
            _ => None,
        },
        Some(v) if kind == "number" => Some(Val::Num(v.number())),
        Some(v) => Some(Val::Text(v.string())),
    };
    Prop { name, value, ty, ro: "" }
}

/// What `readModel(ed)` reads in one pass over the model's relations.
pub struct Model<'a, 'b> {
    w: &'a mut W<'b>,
    cache: HashMap<u64, Option<Line>>,
    pub by_guid: HashMap<String, Id>,
    own: HashMap<u64, Vec<Id>>,
    type_of: HashMap<u64, Id>,
    parent: HashMap<u64, Id>,
    set_cache: HashMap<u64, Option<(String, Vec<Prop>)>>,
    info_cache: HashMap<u64, Info>,
}

fn key(id: Id) -> u64 {
    cc_io_ifc::model::id_key(id)
}

impl<'a, 'b> Model<'a, 'b> {
    pub fn read(w: &'a mut W<'b>) -> R<Model<'a, 'b>> {
        let mut m = Model {
            w,
            cache: HashMap::new(),
            by_guid: HashMap::new(),
            own: HashMap::new(),
            type_of: HashMap::new(),
            parent: HashMap::new(),
            set_cache: HashMap::new(),
            info_cache: HashMap::new(),
        };
        for id in m.w.api.ids("IFCPRODUCT", true) {
            let g = m.get(id).map(|l| text_of(l.a("GlobalId"))).unwrap_or_default();
            if !g.is_empty() {
                m.by_guid.insert(g, id);
            }
        }
        for rid in m.w.api.ids("IFCRELDEFINESBYPROPERTIES", false) {
            let Some(r) = m.get(rid) else { continue };
            let Some(def) = r.a("RelatingPropertyDefinition").href() else { continue };
            for h in r.a("RelatedObjects").hrefs() {
                m.own.entry(key(h)).or_default().push(def);
            }
        }
        for rid in m.w.api.ids("IFCRELDEFINESBYTYPE", false) {
            let Some(r) = m.get(rid) else { continue };
            if let Some(ty) = r.a("RelatingType").href() {
                for h in r.a("RelatedObjects").hrefs() {
                    m.type_of.insert(key(h), ty);
                }
            }
        }
        for rid in m.w.api.ids("IFCRELCONTAINEDINSPATIALSTRUCTURE", false) {
            let Some(r) = m.get(rid) else { continue };
            let Some(st) = r.a("RelatingStructure").href() else { continue };
            for h in r.a("RelatedElements").hrefs() {
                m.parent.insert(key(h), st);
            }
        }
        for rid in m.w.api.ids("IFCRELAGGREGATES", false) {
            let Some(r) = m.get(rid) else { continue };
            let Some(up) = r.a("RelatingObject").href() else { continue };
            for h in r.a("RelatedObjects").hrefs() {
                m.parent.entry(key(h)).or_insert(up);
            }
        }
        Ok(m)
    }

    fn get(&mut self, id: Id) -> Option<Line> {
        if !self.cache.contains_key(&key(id)) {
            let l = self.w.api.line(id).ok().flatten();
            self.cache.insert(key(id), l);
        }
        self.cache.get(&key(id)).cloned().flatten()
    }

    fn set_of(&mut self, id: Id) -> Option<(String, Vec<Prop>)> {
        if !self.set_cache.contains_key(&key(id)) {
            let s = self.get(id);
            let v = s.and_then(|s| {
                let quantity = s.get("Quantities").is_some();
                let rows = if quantity { s.get("Quantities") } else { s.get("HasProperties") };
                let name = text_of(s.a("Name"));
                match rows {
                    Some(JV::L(l)) if !name.is_empty() => {
                        let mut props = Vec::new();
                        for h in l {
                            let Some(hid) = h.href() else { continue };
                            if let Some(p) = self.get(hid) {
                                if p.a("Name").truthy() {
                                    props.push(prop_of(&p, quantity || name.starts_with("Qto_")));
                                }
                            }
                        }
                        Some((name, props))
                    }
                    _ => None,
                }
            });
            self.set_cache.insert(key(id), v);
        }
        self.set_cache.get(&key(id)).cloned().flatten()
    }

    /// `info(id)`: one element's attributes and its `Set.Property` values (the element's own value wins).
    pub fn info(&mut self, id: Id) -> Info {
        if let Some(i) = self.info_cache.get(&key(id)) {
            return i.clone();
        }
        let l = self.get(id);
        let cls = l.as_ref().map(|l| l.class.to_string()).unwrap_or_default();
        let ty = self.type_of.get(&key(id)).copied().and_then(|t| self.get(t));
        let mut props: Vec<(String, PropCell)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut take = |m: &mut Self, set_id: Id, from_type: bool, props: &mut Vec<(String, PropCell)>| {
            let Some((sname, sprops)) = m.set_of(set_id) else { return };
            for p in sprops {
                let k = col_name(&sname, &p.name);
                if seen.insert(k.clone()) {
                    let ro = if !p.ro.is_empty() {
                        p.ro
                    } else if is_internal(&sname) {
                        "readonly"
                    } else {
                        ""
                    };
                    props.push((k, PropCell { set: sname.clone(), prop: p.name, value: p.value, ty: p.ty, ro, from_type }));
                }
            }
        };
        for d in self.own.get(&key(id)).cloned().unwrap_or_default() {
            take(self, d, false, &mut props);
        }
        if let Some(t) = &ty {
            if let JV::L(hs) = t.a("HasPropertySets") {
                for h in hs {
                    if let Some(hid) = h.href() {
                        take(self, hid, true, &mut props);
                    }
                }
            }
        }
        let mut storey = String::new();
        let mut up = self.parent.get(&key(id)).copied();
        for _ in 0..12 {
            let Some(u) = up else { break };
            let line = self.get(u);
            if line.as_ref().is_some_and(|x| &*x.class == "IfcBuildingStorey") {
                storey = line.map(|x| text_of(x.a("Name"))).unwrap_or_default();
                break;
            }
            up = self.parent.get(&key(u)).copied();
        }
        let out = Info {
            id,
            cls,
            guid: l.as_ref().map(|x| text_of(x.a("GlobalId"))).unwrap_or_default(),
            name: l.as_ref().map(|x| text_of(x.a("Name"))).unwrap_or_default(),
            mark: l.as_ref().map(|x| text_of(x.a("Tag"))).unwrap_or_default(),
            has_mark: l.as_ref().is_some_and(|x| x.get("Tag").is_some()),
            type_name: ty.as_ref().map(|x| text_of(x.a("Name"))).unwrap_or_default(),
            storey,
            props,
        };
        self.info_cache.insert(key(id), out.clone());
        out
    }
}

/// `kindsOf(ed)`: the kinds of element (and rooms) the model holds, `[(class, guids)]`, the most numerous first.
pub fn kinds_of(w: &mut W<'_>) -> Vec<(String, Vec<String>)> {
    let mut by: Vec<(String, Vec<String>)> = Vec::new();
    for root in ["IFCELEMENT", "IFCSPACE"] {
        for id in w.api.ids(root, true) {
            let Ok(Some(l)) = w.api.line(id) else { continue };
            let c = l.class.to_string();
            let g = text_of(l.a("GlobalId"));
            if g.is_empty() || skip_class(&c) {
                continue;
            }
            let k = base_class(&c);
            match by.iter_mut().find(|(n, _)| *n == k) {
                Some((_, v)) => v.push(g),
                None => by.push((k, vec![g])),
            }
        }
    }
    by.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| locale_cmp(&a.0, &b.0)));
    by
}

struct Col {
    set: String,
    prop: String,
    kind: String,
}

fn order(a: &str, b: &str) -> std::cmp::Ordering {
    locale_cmp(a, b)
}

/// `propsTable(ed, guids, { maxColumns })`.
pub fn props_table(w: &mut W<'_>, guids: &[String], max_columns: usize) -> R<PropsTable> {
    let mut m = Model::read(w)?;
    let mut ids: Vec<Id> = Vec::new();
    // `[...new Set(guids)].slice(0, MAX_ELEMENTS).map(byGuid).filter(defined)`
    let mut uniq: Vec<&String> = Vec::new();
    let mut s2: HashSet<&str> = HashSet::new();
    for g in guids {
        if s2.insert(g.as_str()) {
            uniq.push(g);
        }
    }
    for g in uniq.into_iter().take(MAX_ELEMENTS) {
        if let Some(id) = m.by_guid.get(g.as_str()) {
            ids.push(*id);
        }
    }
    let rows: Vec<Info> = ids.into_iter().map(|id| m.info(id)).collect();
    let mut cols: Vec<(String, Col)> = Vec::new();
    for i in &rows {
        for (k, p) in &i.props {
            let kind = if !p.ro.is_empty() {
                "read only"
            } else if !p.ty.is_empty() {
                kind_of_type(&p.ty)
            } else {
                ""
            };
            match cols.iter_mut().find(|(n, _)| n == k) {
                None => cols.push((k.clone(), Col { set: p.set.clone(), prop: p.prop.clone(), kind: kind.to_string() })),
                Some((_, c)) => {
                    if c.kind.is_empty() || c.kind == kind {
                        c.kind = kind.to_string();
                    } else if !kind.is_empty() && c.kind != "read only" {
                        c.kind = if kind == "read only" { "read only".into() } else { "text".into() };
                    }
                }
            }
        }
    }
    for i in &rows {
        if let Some((set, props)) = offer_of(&base_class(&i.cls)) {
            for prop in props {
                let k = col_name(set, prop);
                if !cols.iter().any(|(n, _)| *n == k) {
                    cols.push((k, Col { set: set.into(), prop: prop.into(), kind: "text".into() }));
                }
            }
        }
    }
    cols.sort_by(|a, b| order(&a.1.set, &b.1.set).then_with(|| order(&a.1.prop, &b.1.prop)));
    let split = max_columns.min(cols.len());
    let left: Vec<String> = cols.iter().skip(split).map(|(k, _)| k.clone()).collect();
    let used: Vec<&(String, Col)> = cols.iter().take(split).collect();
    let mut head: Vec<String> = FIXED.iter().map(|s| s.to_string()).collect();
    head.extend(used.iter().map(|(k, _)| k.clone()));
    let mut kinds: Vec<String> =
        ["read only", "read only", "text", "text", "read only", "read only"].iter().map(|s| s.to_string()).collect();
    kinds.extend(used.iter().map(|(_, c)| if c.kind.is_empty() { "text".to_string() } else { c.kind.clone() }));
    let out_rows: Vec<Vec<Val>> = rows
        .iter()
        .map(|i| {
            let mut r = vec![
                Val::Text(i.guid.clone()),
                Val::Text(i.cls.clone()),
                Val::Text(i.name.clone()),
                Val::Text(i.mark.clone()),
                Val::Text(i.type_name.clone()),
                Val::Text(i.storey.clone()),
            ];
            r.extend(used.iter().map(|(k, _)| i.prop(k).and_then(|p| p.value.clone()).unwrap_or(Val::Text(String::new()))));
            r
        })
        .collect();
    Ok(PropsTable { head, kinds, rows: out_rows, left, count: rows.len() })
}

/// `tableToCsv(t)`: the text with a byte-order mark.
pub fn table_to_csv(t: &PropsTable) -> String {
    let head: Vec<Cell> = t.head.iter().map(|h| Cell::Str(h.clone())).collect();
    let mut rows: Vec<Vec<Cell>> = vec![t.kinds.iter().map(|k| Cell::Str(k.clone())).collect()];
    for r in &t.rows {
        rows.push(r.iter().map(|v| Cell::Str(v.cell_text())).collect());
    }
    format!("\u{feff}{}", table_csv(&head, &rows))
}

/// What `readPropsTable` refuses.
#[derive(Clone, Debug, PartialEq)]
pub enum PropsErr {
    /// no GlobalId column in the first ten rows (the JS error code `noguid`)
    NoGuid,
    /// a spreadsheet (zip) input: its reader is not in this crate
    Xlsx,
    /// the CSV reader's refusal code (`too_big`, `too_wide`, `too_long`)
    Csv(String),
}

/// A file read back (`readPropsTable`'s result).
#[derive(Clone, Debug, PartialEq)]
pub struct PropsFile {
    pub head: Vec<String>,
    pub kinds: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub guid_col: usize,
    pub delimiter: String,
}

fn js_trim(s: &str) -> String {
    s.trim_matches(|c: char| cc_cad::js::is_ws(c)).to_string()
}

/// `readPropsTable(input, name)` for text (a CSV): the header row (within the first ten rows) holding `GlobalId`, the kind row
/// when there is one, and the rows that are not all empty. A `'` before a cell a spreadsheet would run as a formula is taken off.
pub fn read_props_table(input: &[u8]) -> Result<PropsFile, PropsErr> {
    if input.len() > 3 && input.first() == Some(&0x50) && input.get(1) == Some(&0x4b) {
        return Err(PropsErr::Xlsx);
    }
    let text = String::from_utf8_lossy(input);
    let (sheet, delim) = read_csv(&text).map_err(PropsErr::Csv)?;
    let clean = |v: &str| -> String {
        let mut s = v.to_string();
        let mut cs = s.chars();
        if cs.next() == Some('\'') && cs.next().is_some_and(|c| "=+-@\t\r".contains(c)) {
            s = s.chars().skip(1).collect();
        }
        js_trim(&s)
    };
    const KIND_WORDS: [&str; 4] = ["read only", "text", "number", "yes-no"];
    for h in 0..sheet.len().min(10) {
        let Some(row) = sheet.get(h) else { continue };
        let head: Vec<String> = row.iter().map(|c| clean(c)).collect();
        let Some(guid_col) = head.iter().position(|c| c.to_lowercase() == "globalid") else { continue };
        let mut rows: Vec<Vec<String>> =
            sheet.iter().skip(h + 1).map(|r| (0..head.len()).map(|i| r.get(i).map(|c| clean(c)).unwrap_or_default()).collect()).collect();
        let mut kinds: Vec<String> = head.iter().map(|_| String::new()).collect();
        if rows.first().is_some_and(|r| r.get(guid_col).is_some_and(|c| KIND_WORDS.contains(&c.to_lowercase().as_str()))) {
            kinds = rows.remove(0).iter().map(|c| c.to_lowercase()).collect();
        }
        rows.retain(|r| r.iter().any(|c| !c.is_empty()));
        return Ok(PropsFile { head, kinds, rows, guid_col, delimiter: delim.to_string() });
    }
    Err(PropsErr::NoGuid)
}

/// `same15(a, b)`: equal to the 15 digits a spreadsheet keeps.
pub fn same15(a: f64, b: f64) -> bool {
    a == b || str_num(&cc_m3d::js::to_precision(a, 15)) == str_num(&cc_m3d::js::to_precision(b, 15))
}
