//! cut-priority.js — the cut priority of elements and the project's start values, kept in the IFC (0.14 MW.495): an element's own value
//! is the property set `CadCraft_CutPriority`, property `Priority` (IfcInteger 0..999; -1 = none, the start value of its category applies);
//! the project's table of category start values is the same set on the IfcProject, one property per category. The editor wrappers
//! (`op(fn)`: a writer and one journal) are [`W::run`] around [`set_type_priority`], [`set_cut_priority`], [`set_category`].

use std::collections::HashMap;

use cc_io_ifc::model::{Id, id_key};

use crate::api::{JsErr, R};
use crate::draw::m;
use crate::draw::section_cut_priority::{CATEGORY_PRIORITY, PRIORITY_MAX};
use crate::draw::writer::{W, row};
use crate::wapi::{JV, P};

pub const CUT_PRIORITY_PSET: &str = "CadCraft_CutPriority";
/// `CATEGORY_PROPS`: category key, property name.
pub const CATEGORY_PROPS: [(&str, &str); 8] = [
    ("column", "Column"),
    ("beam", "Beam"),
    ("structuralFloor", "StructuralFloor"),
    ("wall", "Wall"),
    ("floor", "Floor"),
    ("roof", "Roof"),
    ("finish", "Finish"),
    ("other", "Other"),
];

/// `whole(v)`: `Number(v)` when it is a whole priority 0..999 (rounded), else None.
fn whole(v: f64) -> Option<f64> {
    if v.is_finite() && v >= 0.0 && v <= PRIORITY_MAX { Some(m::round(v)) } else { None }
}
fn start_value(cat: &str) -> f64 {
    CATEGORY_PRIORITY.iter().find(|(k, _)| *k == cat).map_or(400.0, |(_, v)| *v)
}

/// `readCategoryTable(w)`: every category's value, the start values filled in.
pub fn read_category_table(w: &mut W<'_>) -> R<Vec<(&'static str, f64)>> {
    let pj = w.ids("IFCPROJECT").first().copied();
    let ps = match pj {
        Some(p) => w.read_pset(p, CUT_PRIORITY_PSET)?,
        None => None,
    };
    Ok(CATEGORY_PROPS
        .iter()
        .map(|(c, name)| {
            let v = ps.as_ref().and_then(|p| p.get(*name)).map_or(f64::NAN, P::number);
            (*c, whole(v).unwrap_or_else(|| start_value(c)))
        })
        .collect())
}

/// `readOwnPriorities(w)`: element id → its own value (one pass over the property links), in the order they were first set.
pub fn read_own_priorities(w: &mut W<'_>) -> R<Vec<(Id, f64)>> {
    let mut out: Vec<(Id, f64)> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    for rid in w.ids("IFCRELDEFINESBYPROPERTIES") {
        let Some(r) = w.line(rid)? else { continue };
        let Some(d) = r.a("RelatingPropertyDefinition").href() else { continue };
        let Some(ps) = w.line(d)? else { continue };
        if ps.a("Name").val_str().as_deref() != Some(CUT_PRIORITY_PSET) {
            continue;
        }
        let mut n: Option<f64> = None;
        for h in ps.a("HasProperties").hrefs() {
            if let Some(p) = w.line(h)?
                && p.a("Name").val_str().as_deref() == Some("Priority")
            {
                n = whole(p.a("NominalValue").val().number());
            }
        }
        let Some(n) = n else { continue };
        for h in r.a("RelatedObjects").hrefs() {
            match at.get(&id_key(h)) {
                Some(&i) => out[i].1 = n,
                None => {
                    at.insert(id_key(h), out.len());
                    out.push((h, n));
                }
            }
        }
    }
    Ok(out)
}

/// `typeOfMap(w)`: element id → its type id.
pub fn type_of_map(w: &mut W<'_>) -> R<Vec<(Id, Id)>> {
    let mut out: Vec<(Id, Id)> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        let Some(r) = w.line(rid)? else { continue };
        let Some(t) = r.a("RelatingType").href().filter(|t| *t != 0.0) else { continue };
        for h in r.a("RelatedObjects").hrefs() {
            match at.get(&id_key(h)) {
                Some(&i) => out[i].1 = t,
                None => {
                    at.insert(id_key(h), out.len());
                    out.push((h, t));
                }
            }
        }
    }
    Ok(out)
}

/// `typePset(w, tid)`: the type's own cut priority set: its id and line.
fn type_pset(w: &mut W<'_>, tid: Id) -> R<Option<(Id, crate::wapi::Line)>> {
    let Some(l) = w.line(tid)? else { return Ok(None) };
    for h in l.a("HasPropertySets").hrefs() {
        if let Some(ps) = w.line(h)?
            && ps.a("Name").val_str().as_deref() == Some(CUT_PRIORITY_PSET)
        {
            return Ok(Some((h, ps)));
        }
    }
    Ok(None)
}

/// `readTypePriority(w, tid)`
pub fn read_type_priority(w: &mut W<'_>, tid: Id) -> R<Option<f64>> {
    let Some((_, d)) = type_pset(w, tid)? else { return Ok(None) };
    for h in d.a("HasProperties").hrefs() {
        if let Some(p) = w.line(h)?
            && p.a("Name").val_str().as_deref() == Some("Priority")
        {
            return Ok(whole(p.a("NominalValue").val().number()));
        }
    }
    Ok(None)
}

/// What `readCutPriorities` answers: own values and type links by (key base +) id, the types' values, the category table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutPriorities {
    pub own: Vec<(f64, f64)>,
    pub type_of: Vec<(f64, f64)>,
    pub types: Vec<(f64, f64)>,
    pub cats: Vec<(&'static str, f64)>,
}

/// `readCutPriorities(w, keyBase)`: object keys come out in ascending order, as a JS object lists integer keys.
pub fn read_cut_priorities(w: &mut W<'_>, key_base: f64) -> R<CutPriorities> {
    let mut own: Vec<(f64, f64)> = read_own_priorities(w)?.into_iter().map(|(id, n)| (key_base + id, n)).collect();
    let mut type_of: Vec<(f64, f64)> = Vec::new();
    let mut types: Vec<(f64, Option<f64>)> = Vec::new();
    for (id, t) in type_of_map(w)? {
        let have = types.iter().find(|(k, _)| *k == t).map(|(_, v)| *v);
        let v = match have {
            Some(v) => v,
            None => {
                let v = read_type_priority(w, t)?;
                types.push((t, v));
                v
            }
        };
        if v.is_some() {
            match type_of.iter_mut().find(|(k, _)| *k == key_base + id) {
                Some(x) => x.1 = t,
                None => type_of.push((key_base + id, t)),
            }
        }
    }
    let mut types: Vec<(f64, f64)> = types.into_iter().filter_map(|(k, v)| v.map(|v| (k, v))).collect();
    let by_key = |a: &(f64, f64), b: &(f64, f64)| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal);
    own.sort_by(by_key);
    type_of.sort_by(by_key);
    types.sort_by(by_key);
    Ok(CutPriorities { own, type_of, types, cats: read_category_table(w)? })
}

fn value_of(n: Option<f64>) -> R<f64> {
    match n {
        None => Ok(-1.0),
        Some(x) => whole(x).ok_or_else(|| JsErr("cut priority: 0 to 999".into())),
    }
}

/// `setTypePriorityOp(tid, n)` run on the writer (call it inside [`W::run`]): set (0..999) or clear (None) the value of a type.
pub fn set_type_priority(w: &mut W<'_>, tid: Id, n: Option<f64>) -> R<Id> {
    let v = value_of(n)?;
    match type_pset(w, tid)? {
        None => {
            let ps = w.pset(CUT_PRIORITY_PSET, &[row("Priority", "IFCINTEGER", P::Num(v))])?;
            let mut t = w.touch(tid)?;
            let mut list = match t.a("HasPropertySets") {
                JV::L(l) => l.clone(),
                _ => Vec::new(),
            };
            list.push(JV::H(ps));
            t.set("HasPropertySets", JV::L(list));
            w.write(&mut t)?;
        }
        Some((_, d)) => {
            for h in d.a("HasProperties").hrefs() {
                let named = w.line(h)?.is_some_and(|p| p.a("Name").val_str().as_deref() == Some("Priority"));
                if named {
                    let mut q = w.touch(h)?;
                    q.set("NominalValue", w.t("IFCINTEGER", P::Num(v)));
                    w.write(&mut q)?;
                }
            }
        }
    }
    Ok(tid)
}

/// `setCutPriorityOp(list, n)` on the writer: set (a whole number 0..999) or clear (None) the own value of elements; the ids done.
pub fn set_cut_priority(w: &mut W<'_>, list: &[Id], n: Option<f64>) -> R<Vec<Id>> {
    let v = value_of(n)?;
    let mut done: Vec<Id> = Vec::new();
    for &id in list {
        if done.iter().any(|d| id_key(*d) == id_key(id)) {
            continue;
        }
        w.upsert_pset(id, CUT_PRIORITY_PSET, &[row("Priority", "IFCINTEGER", P::Num(v))])?;
        done.push(id);
    }
    Ok(done)
}

/// `setCategoryOp(table)` on the writer: the project's table of start values (`table[c]` None = the start value).
pub fn set_category(w: &mut W<'_>, table: &HashMap<String, f64>) -> R<Id> {
    let pj = w.ids("IFCPROJECT").first().copied().ok_or_else(|| JsErr("TypeError: Cannot read properties of undefined".into()))?;
    let rows: Vec<_> = CATEGORY_PROPS
        .iter()
        .map(|(c, name)| {
            let v = table.get(*c).copied().and_then(whole).unwrap_or_else(|| start_value(c));
            row(name, "IFCINTEGER", P::Num(v))
        })
        .collect();
    w.upsert_pset(pj, CUT_PRIORITY_PSET, &rows)?;
    Ok(pj)
}
