//! classify-model.js (0.10 BK.94): classification codes in the model's own IFC. In the file a code is what every BIM program reads:
//! `IfcRelAssociatesClassification` → `IfcClassificationReference` (the code in Identification, IFC2X3 ItemReference; the title in Name) →
//! `IfcClassification` (the system). An element's own code wins over its type's; a project default by class is written as a real association
//! too, marked by the relation's Name `CadCraft default`, and goes as soon as the element or its type has a code of its own. The rules and the
//! packs are classify_rules.rs.

use std::collections::HashMap;

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J, json};

use crate::api::R;
use crate::draw::classify_rules::{ByCode, Coded, Effective, class_key, default_for, effective, system_by_id, system_of};
use crate::draw::type_pack_read::{SYSTEM_IDS, clean_code, clean_title};
use crate::draw::writer::{W, key_err};
use crate::js::slice16;
use crate::jsv::{get, js_keys, parse, stringify, truthy};
use crate::wapi::{JV, Line, P};

pub const CLASSIFY_PSET: &str = "CadCraft_Classification";
pub const DEFAULT_MARK: &str = "CadCraft default";

fn ends_ci(class: &str, tail: &str) -> bool {
    class.to_ascii_lowercase().ends_with(tail)
}
fn is_ref(l: &Line) -> bool {
    ends_ci(&l.class, "classificationreference")
}
fn is_cls(l: &Line) -> bool {
    ends_ci(&l.class, "classification")
}
/// `String(val(x) ?? '')`
fn s_of(v: &JV) -> String {
    match v.val() {
        P::Null | P::Undef => String::new(),
        p => p.string(),
    }
}
/// `l.Identification ?? l.ItemReference`
fn ident_of(l: &Line) -> String {
    match l.get("Identification") {
        Some(v) if !matches!(v, JV::Null) => s_of(v),
        _ => l.get("ItemReference").map(s_of).unwrap_or_default(),
    }
}
/// `L(uri)` for an IfcURIReference attribute (IFC4 keeps the schema's type, not the label's; IFC2X3 keeps the label): '' → null
fn uri(w: &W<'_>, s: &str) -> JV {
    if !w.v4 {
        w.l(s)
    } else if s.is_empty() {
        JV::Null
    } else {
        w.t("IFCURIREFERENCE", P::s(&slice16(s, 255)))
    }
}
fn project_id(w: &W<'_>) -> Option<Id> {
    w.api.ids("IFCPROJECT", false).first().copied()
}
fn line_of(w: &W<'_>, id: Id) -> Option<Line> {
    w.line(id).ok().flatten()
}

/// `cleanRecord(j)`: the project's classification record, cleaned
pub fn clean_record(j: Option<&J>) -> J {
    let mut systems: Vec<J> = Vec::new();
    let (mut defaults, mut schedules) = (false, false);
    let mut default_codes = Map::new();
    let mut editions = Map::new();
    if let Some(j) = j.filter(|j| j.is_object() || j.is_array()) {
        for s in get(j, "systems").and_then(J::as_array).into_iter().flatten() {
            if s.as_str().is_some_and(|x| SYSTEM_IDS.contains(&x)) && !systems.contains(s) {
                systems.push(s.clone());
            }
        }
        defaults = get(j, "defaults") == Some(&J::Bool(true));
        schedules = get(j, "schedules") == Some(&J::Bool(true)); // the schedules show a column per system in use
        if let Some(J::Object(dc)) = get(j, "defaultCodes") {
            for sys in js_keys(dc) {
                let Some(J::Object(map)) = dc.get(sys) else { continue };
                if !SYSTEM_IDS.contains(&sys.as_str()) {
                    continue;
                }
                let mut out = Map::new();
                for cls in js_keys(map).into_iter().take(200) {
                    let v = &map[cls];
                    let code = clean_code(Some(if let J::Array(a) = v { a.first().unwrap_or(&J::Null) } else { v }));
                    let title = if let J::Array(a) = v { clean_title(a.get(1)) } else { String::new() };
                    if class_key(cls) && !code.is_empty() {
                        out.insert(cls.clone(), json!([code, title]));
                    }
                }
                if !out.is_empty() {
                    default_codes.insert(sys.clone(), J::Object(out));
                }
            }
        }
        if let Some(J::Object(ed)) = get(j, "editions") {
            for sys in js_keys(ed) {
                let t = clean_title(ed.get(sys));
                if SYSTEM_IDS.contains(&sys.as_str()) && !t.is_empty() {
                    editions.insert(sys.clone(), json!(slice16(&t, 80)));
                }
            }
        }
    }
    json!({ "version": 1, "systems": systems, "defaults": defaults, "schedules": schedules, "defaultCodes": default_codes, "editions": editions })
}
/// `readProjectClassification(w)`
pub fn read_project_classification(w: &mut W<'_>) -> R<J> {
    let Some(p) = project_id(w) else { return Ok(clean_record(None)) };
    let raw = w.read_pset(p, CLASSIFY_PSET)?.and_then(|m| m.get("Record").cloned()).filter(P::truthy);
    let Some(raw) = raw else { return Ok(clean_record(None)) };
    Ok(match parse(&raw.string()) {
        Some(j) if get(&j, "version").and_then(J::as_f64) == Some(1.0) => clean_record(Some(&j)),
        _ => clean_record(None),
    })
}
/// `writeProjectClassification(w, rec)`: the record on IfcProject (CadCraft_Classification.Record), cleaned
pub fn write_project_classification(w: &mut W<'_>, rec: &J) -> R<J> {
    let Some(p) = project_id(w) else { return Err(key_err("classify.err.noproject")) };
    let clean = clean_record(Some(rec));
    w.upsert_pset(p, CLASSIFY_PSET, &[("Record".into(), "IFCTEXT".into(), P::s(&stringify(&clean)))])?;
    Ok(clean)
}

/// One classification a line carries (`classificationIndex`'s rows).
#[derive(Clone, Debug, PartialEq)]
pub struct CodeRef {
    pub rel: Id,
    pub reference: Id,
    pub system_name: String,
    pub system: Option<&'static str>,
    pub code: String,
    pub title: String,
    /// None for an IfcClassification used as a reference (the JavaScript has no such field)
    pub edition: Option<String>,
    pub location: Option<String>,
    pub is_default: bool,
}
/// `classificationIndex(w)`: one pass over the file's classification relations (insertion order kept, as a JavaScript Map)
#[derive(Clone, Debug, Default)]
pub struct ClassIndex {
    pub by_object: Vec<(Id, Vec<CodeRef>)>,
    pub type_of: Vec<(Id, Id)>,
    pos: HashMap<u64, usize>,
    tpos: HashMap<u64, usize>,
}
impl ClassIndex {
    pub fn rows(&self, id: Id) -> &[CodeRef] {
        self.pos.get(&id_key(id)).map_or(&[], |i| &self.by_object[*i].1)
    }
    pub fn has_rows(&self, id: Id) -> bool {
        self.pos.contains_key(&id_key(id))
    }
    pub fn type_id(&self, id: Id) -> Option<Id> {
        self.tpos.get(&id_key(id)).map(|i| self.type_of[*i].1)
    }
    fn push(&mut self, id: Id, r: CodeRef) {
        let i = *self.pos.entry(id_key(id)).or_insert_with(|| {
            self.by_object.push((id, Vec::new()));
            self.by_object.len() - 1
        });
        self.by_object[i].1.push(r);
    }
    fn set_type(&mut self, id: Id, t: Id) {
        match self.tpos.get(&id_key(id)) {
            Some(i) => self.type_of[*i].1 = t,
            None => {
                self.tpos.insert(id_key(id), self.type_of.len());
                self.type_of.push((id, t));
            }
        }
    }
}
/// `sysLine(h)`: the IfcClassification a reference (or reference of a reference) points at
fn sys_line(w: &W<'_>, h: Option<Id>, depth: usize) -> Option<Line> {
    let l = line_of(w, h?)?;
    if depth > 8 {
        return None;
    }
    if is_ref(&l) { sys_line(w, l.a("ReferencedSource").href(), depth + 1) } else { Some(l) }
}
pub fn classification_index(w: &W<'_>) -> ClassIndex {
    let mut ix = ClassIndex::default();
    let mut refs: HashMap<u64, Option<CodeRef>> = HashMap::new();
    let mut ref_of = |id: Id| -> Option<CodeRef> {
        if let Some(r) = refs.get(&id_key(id)) {
            return r.clone();
        }
        let l = line_of(w, id);
        let r = match l {
            Some(l) if is_ref(&l) => {
                let source = l.a("ReferencedSource").href();
                let system_name = sys_line(w, source, 0).map(|s| s_of(s.a("Name"))).unwrap_or_default();
                Some(CodeRef {
                    rel: id,
                    reference: id,
                    system: system_of(&system_name),
                    system_name,
                    code: ident_of(&l),
                    title: s_of(l.a("Name")),
                    edition: Some(sys_line(w, source, 0).map(|s| s_of(s.a("Edition"))).unwrap_or_default()),
                    location: Some(s_of(l.a("Location"))),
                    is_default: false,
                })
            }
            Some(l) if is_cls(&l) => {
                let system_name = s_of(l.a("Name"));
                Some(CodeRef {
                    rel: id,
                    reference: id,
                    system: system_of(&system_name),
                    system_name,
                    code: String::new(),
                    title: String::new(),
                    edition: None,
                    location: None,
                    is_default: false,
                })
            }
            _ => None,
        };
        refs.insert(id_key(id), r.clone());
        r
    };
    for rid in w.api.ids("IFCRELASSOCIATESCLASSIFICATION", false) {
        let Some(r) = line_of(w, rid) else { continue };
        let Some(reference) = r.a("RelatingClassification").href().and_then(&mut ref_of) else { continue };
        let is_default = r.a("Name").val_str().as_deref() == Some(DEFAULT_MARK);
        for h in r.a("RelatedObjects").hrefs() {
            ix.push(h, CodeRef { rel: rid, is_default, ..reference.clone() });
        }
    }
    for rid in w.api.ids("IFCRELDEFINESBYTYPE", false) {
        let Some(r) = line_of(w, rid) else { continue };
        if let Some(t) = r.a("RelatingType").href() {
            for h in r.a("RelatedObjects").hrefs() {
                ix.set_type(h, t);
            }
        }
    }
    ix
}

/// An entry of a system the three known ones do not name (or that carries an address).
#[derive(Clone, Debug, PartialEq)]
pub struct OtherCode {
    pub system_name: String,
    pub code: String,
    pub title: String,
    pub edition: String,
    pub location: String,
    pub from: &'static str,
}
/// What `codesOf` gives.
#[derive(Clone, Debug)]
pub struct Codes {
    pub own: ByCode,
    pub ty: ByCode,
    pub fallback: ByCode,
    pub effective: Vec<(String, Effective)>,
    pub type_id: Option<Id>,
    pub others: Vec<OtherCode>,
    pub linked: Vec<OtherCode>,
}
fn by_system(rows: &[CodeRef], pick: impl Fn(&CodeRef) -> bool) -> ByCode {
    let mut out: ByCode = Vec::new();
    for r in rows {
        if let Some(s) = r.system.filter(|_| !r.code.is_empty() && pick(r))
            && !out.iter().any(|(k, _)| k == s)
        {
            out.push((s.to_string(), Coded { code: r.code.clone(), title: r.title.clone() }));
        }
    }
    out
}
/// `codesOf(w, id, ix)`
pub fn codes_of(ix: &ClassIndex, id: Id) -> Codes {
    let mine = ix.rows(id);
    let type_id = ix.type_id(id);
    let type_rows: &[CodeRef] = type_id.map_or(&[], |t| ix.rows(t));
    let own = by_system(mine, |r| !r.is_default);
    let fallback = by_system(mine, |r| r.is_default);
    let ty = by_system(type_rows, |_| true);
    let other = |from: &'static str| {
        move |r: &CodeRef| OtherCode {
            system_name: r.system_name.clone(),
            code: r.code.clone(),
            title: r.title.clone(),
            edition: r.edition.clone().unwrap_or_default(),
            location: r.location.clone().unwrap_or_default(),
            from,
        }
    };
    let mut others: Vec<OtherCode> = mine.iter().filter(|r| r.system.is_none() && !r.code.is_empty()).map(other("element")).collect();
    others.extend(type_rows.iter().filter(|r| r.system.is_none() && !r.code.is_empty()).map(other("type")));
    // entries that carry their address (a data dictionary's, or any file's): shown with the link, whatever their system is called
    let has_loc = |r: &&CodeRef| r.location.as_deref().is_some_and(|l| !l.is_empty()) && !r.code.is_empty();
    let mut linked: Vec<OtherCode> = mine.iter().filter(has_loc).map(other("element")).collect();
    linked.extend(type_rows.iter().filter(has_loc).map(other("type")));
    Codes { effective: effective(&own, &ty, &fallback), own, ty, fallback, type_id, others, linked }
}
/// `effectiveCodes(w, system)`: element id → its effective code in that system, for schedules
pub fn effective_codes(w: &W<'_>, system: &str) -> Vec<(Id, Effective)> {
    let ix = classification_index(w);
    let mut seen: Vec<Id> = ix.by_object.iter().map(|(i, _)| *i).collect();
    for (i, _) in &ix.type_of {
        if !seen.iter().any(|x| id_key(*x) == id_key(*i)) {
            seen.push(*i);
        }
    }
    let mut out = Vec::new();
    for id in seen {
        if let Some((_, e)) = codes_of(&ix, id).effective.into_iter().find(|(s, _)| s == system) {
            out.push((id, e));
        }
    }
    out
}

/// The system's IfcClassification in this file (the first whose name means it), made when there is none.
fn classification_line(w: &mut W<'_>, system: &str, edition: &str) -> R<Id> {
    let sys = system_by_id(system).ok_or_else(|| key_err("classify.err.system"))?;
    let mut found: Option<Id> = None;
    for id in w.api.ids("IFCCLASSIFICATION", false) {
        let n = s_of(w.must(id)?.a("Name"));
        if system_of(&n) == Some(system) {
            if n == sys.ifc_name {
                return Ok(id);
            }
            found = found.or(Some(id));
        }
    }
    if let Some(f) = found {
        return Ok(f);
    }
    let args = if w.v4 {
        vec![w.l(sys.publisher), w.l(edition), JV::Null, w.l(sys.ifc_name), JV::Null, JV::Null, JV::Null]
    } else {
        vec![w.l(sys.publisher), w.l(if edition.is_empty() { "not stated" } else { edition }), JV::Null, w.l(sys.ifc_name)]
    };
    w.make("IFCCLASSIFICATION", args)
}
fn reference_line(w: &mut W<'_>, system: &str, code: &str, title: &str, edition: &str) -> R<Id> {
    let cls = classification_line(w, system, edition)?;
    for id in w.api.ids("IFCCLASSIFICATIONREFERENCE", false) {
        let l = w.must(id)?;
        if l.a("ReferencedSource").href().map(id_key) != Some(id_key(cls)) || ident_of(&l) != code {
            continue;
        }
        if !title.is_empty() && s_of(l.a("Name")) != title {
            let mut q = w.touch(id)?;
            q.set("Name", w.l(title));
            w.write(&mut q)?;
        }
        return Ok(id);
    }
    let ident = w.t("IFCIDENTIFIER", P::s(code));
    let args = if w.v4 {
        vec![JV::Null, ident, w.l(title), JV::H(cls), JV::Null, JV::Null]
    } else {
        vec![JV::Null, ident, w.l(title), JV::H(cls)]
    };
    w.make("IFCCLASSIFICATIONREFERENCE", args)
}
fn unrelate(w: &mut W<'_>, rel: Id, id: Id) -> R<()> {
    let mut r = w.touch(rel)?;
    let rest: Vec<JV> = match r.a("RelatedObjects") {
        JV::L(l) => l.iter().filter(|h| h.href().map(id_key) != Some(id_key(id))).cloned().collect(),
        _ => Vec::new(),
    };
    if !rest.is_empty() {
        r.set("RelatedObjects", JV::L(rest));
        return w.write(&mut r);
    }
    let reference = r.a("RelatingClassification").href();
    w.api.delete(rel);
    // a reference nothing points at any more goes too (the IfcClassification stays: it names the system the project uses)
    if let Some(rf) = reference {
        let used = w
            .api
            .ids("IFCRELASSOCIATESCLASSIFICATION", false)
            .into_iter()
            .any(|x| line_of(w, x).and_then(|l| l.a("RelatingClassification").href()).map(id_key) == Some(id_key(rf)));
        if !used && line_of(w, rf).is_some_and(|l| is_ref(&l)) {
            w.touch_only(rf)?;
            w.api.delete(rf);
        }
    }
    Ok(())
}
/// `r.Name` as `val(r.Name) ?? null`
fn mark_of(l: &Line) -> Option<String> {
    match l.a("Name").val() {
        P::Null | P::Undef => None,
        p => Some(p.string()),
    }
}
fn append_related(w: &mut W<'_>, rid: Id, id: Id) -> R<()> {
    let mut q = w.touch(rid)?;
    let mut list = match q.a("RelatedObjects") {
        JV::L(l) => l.clone(),
        _ => Vec::new(),
    };
    list.push(JV::H(id));
    q.set("RelatedObjects", JV::L(list));
    w.write(&mut q)
}
/// `setCode(w, id, system, code, title, { isDefault, ix, edition })`: give `id` this code in `system` (its own, or the marked default); '' takes that kind away. → true when the file changed.
pub fn set_code(
    w: &mut W<'_>,
    id: Id,
    system: &str,
    code: &str,
    title: &str,
    is_default: bool,
    ix: Option<&ClassIndex>,
    edition: &str,
) -> R<bool> {
    if !SYSTEM_IDS.contains(&system) {
        return Err(key_err("classify.err.system"));
    }
    let code = clean_code(Some(&json!(code)));
    let title = clean_title(Some(&json!(title)));
    let owned;
    let ix = match ix {
        Some(i) => i,
        None => {
            owned = classification_index(w);
            &owned
        }
    };
    let rows: Vec<CodeRef> = ix.rows(id).iter().filter(|r| r.system == Some(system) && r.is_default == is_default).cloned().collect();
    if rows.len() == 1 && rows[0].code == code && !code.is_empty() && (rows[0].title == title || title.is_empty()) {
        return Ok(false);
    }
    if rows.is_empty() && code.is_empty() {
        return Ok(false);
    }
    for r in &rows {
        unrelate(w, r.rel, id)?;
    }
    if code.is_empty() {
        return Ok(true);
    }
    let reference = reference_line(w, system, &code, &title, edition)?;
    let mark = if is_default { Some(DEFAULT_MARK) } else { None };
    for rid in w.api.ids("IFCRELASSOCIATESCLASSIFICATION", false) {
        let r = w.must(rid)?;
        if r.a("RelatingClassification").href().map(id_key) != Some(id_key(reference)) || mark_of(&r).as_deref() != mark {
            continue;
        }
        append_related(w, rid, id)?;
        return Ok(true);
    }
    let args = vec![w.guid(), w.owner_history(), w.lo(mark), JV::Null, JV::L(vec![JV::H(id)]), JV::H(reference)];
    w.make("IFCRELASSOCIATESCLASSIFICATION", args)?;
    Ok(true)
}

/// `syncClassDefaults(w)`: project defaults by class, kept true after every change: an element of a class that has a default code and no code of
/// its own (or of its type) in that system carries the default; one that has its own, or whose class has no default any more, carries none.
pub fn sync_class_defaults(w: &mut W<'_>) -> R<usize> {
    let Some(p) = project_id(w) else { return Ok(0) };
    let raw = w.read_pset(p, CLASSIFY_PSET)?.and_then(|m| m.get("Record").cloned());
    let Some(raw) = raw.filter(P::truthy) else { return Ok(0) }; // a file whose project never chose a system: nothing to keep true
    let rec: Option<J> = parse(&raw.string()).map(|j| clean_record(Some(&j)));
    let systems: Vec<String> = rec
        .as_ref()
        .and_then(|r| get(r, "systems"))
        .and_then(J::as_array)
        .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let tables = rec.as_ref().and_then(|r| get(r, "defaultCodes")).cloned().unwrap_or(J::Null);
    let on = rec.as_ref().is_some_and(|r| get(r, "defaults") == Some(&J::Bool(true))) && systems.iter().any(|s| get(&tables, s).is_some());
    let has_marks = |w: &W<'_>| {
        w.api
            .ids("IFCRELASSOCIATESCLASSIFICATION", false)
            .into_iter()
            .any(|rid| line_of(w, rid).is_some_and(|l| l.a("Name").val_str().as_deref() == Some(DEFAULT_MARK)))
    };
    if !on && !has_marks(w) {
        return Ok(0);
    }
    let mut ix = classification_index(w);
    let mut n = 0usize;
    // id → { system: [code, title] }, in the order found
    let mut wanted: Vec<(Id, Vec<(String, (String, String))>)> = Vec::new();
    if on {
        for sys in &systems {
            let Some(J::Object(table)) = get(&tables, sys) else { continue };
            let classes: Map<String, J> =
                js_keys(table).into_iter().map(|k| (k.clone(), table[k].get(0).cloned().unwrap_or(J::Null))).collect();
            let defaults = json!({ "classes": classes });
            let mut seen: Vec<String> = Vec::new();
            for k in js_keys(table) {
                let c = k.split('.').next().unwrap_or("").to_string();
                if seen.contains(&c) {
                    continue;
                }
                seen.push(c.clone());
                for id in w.api.ids(&c.to_uppercase(), true) {
                    let Some(l) = line_of(w, id) else { continue };
                    let pre = match l.a("PredefinedType").val() {
                        v @ (P::Str(_) | P::Num(_) | P::Bool(_)) if v.truthy() => v.string(),
                        _ => String::new(),
                    };
                    let Some(key) = default_for(&defaults, &l.class, &pre) else { continue };
                    let row = js_keys(table).into_iter().map(|k| &table[k]).find(|v| v.get(0).and_then(J::as_str) == Some(key.as_str()));
                    let Some(row) = row else { continue };
                    let c = codes_of(&ix, id);
                    if c.own.iter().any(|(s, _)| s == sys) || c.ty.iter().any(|(s, _)| s == sys) {
                        continue;
                    }
                    let pair = (
                        row.get(0).and_then(J::as_str).unwrap_or("").to_string(),
                        row.get(1).and_then(J::as_str).unwrap_or("").to_string(),
                    );
                    let i = match wanted.iter().position(|(x, _)| id_key(*x) == id_key(id)) {
                        Some(i) => i,
                        None => {
                            wanted.push((id, Vec::new()));
                            wanted.len() - 1
                        }
                    };
                    match wanted[i].1.iter_mut().find(|(s, _)| s == sys) {
                        Some(e) => e.1 = pair,
                        None => wanted[i].1.push((sys.clone(), pair)),
                    }
                }
            }
        }
    }
    // take away the defaults that no longer hold, then give the ones that are missing
    for (id, rows) in ix.by_object.clone() {
        for r in rows {
            let Some(sys) = r.system.filter(|_| r.is_default) else { continue };
            let want = wanted.iter().find(|(x, _)| id_key(*x) == id_key(id)).and_then(|(_, per)| per.iter().find(|(s, _)| s == sys));
            if want.is_some_and(|(_, w)| w.0 == r.code) {
                continue;
            }
            if set_code(w, id, sys, "", "", true, Some(&ix), "")? {
                n += 1;
                ix = classification_index(w);
            }
        }
    }
    let editions = rec.as_ref().and_then(|r| get(r, "editions")).cloned().unwrap_or(J::Null);
    for (id, per) in &wanted {
        for (sys, (code, title)) in per {
            let have = ix.rows(*id).iter().find(|r| r.is_default && r.system == Some(sys.as_str()));
            if have.is_some_and(|h| &h.code == code) {
                continue;
            }
            let ed = get(&editions, sys).and_then(J::as_str).unwrap_or("").to_string();
            if set_code(w, *id, sys, code, title, true, Some(&ix), &ed)? {
                n += 1;
                ix = classification_index(w);
            }
        }
    }
    Ok(n)
}

// ------------------------------------------------------------------------------------------------ a data dictionary's entries
/// The IfcClassification of a dictionary (its name and version), made when there is none.
fn dictionary_line(w: &mut W<'_>, dict: &J) -> R<Id> {
    let name = clean_title(get(dict, "name"));
    let version = slice16(&clean_title(get(dict, "version")), 80);
    for id in w.api.ids("IFCCLASSIFICATION", false) {
        let l = w.must(id)?;
        if s_of(l.a("Name")) == name && (version.is_empty() || s_of(l.a("Edition")) == version) {
            return Ok(id);
        }
    }
    let org = clean_title(get(dict, "organization"));
    let source = w.l(if org.is_empty() { "not stated" } else { &org });
    let uri = get(dict, "uri").filter(|v| truthy(Some(v))).map(|v| crate::jsv::sval(Some(v))).unwrap_or_default();
    let args = if w.v4 {
        vec![source, w.l(&version), JV::Null, w.l(&name), JV::Null, self::uri(w, &uri), JV::Null]
    } else {
        vec![source, w.l(if version.is_empty() { "not stated" } else { &version }), JV::Null, w.l(&name)]
    };
    w.make("IFCCLASSIFICATION", args)
}
/// `dictionaryNames(w, ix)`: the dictionaries whose entries elements of this file carry (classifications with an address on their references), not one of the three systems.
pub fn dictionary_names(ix: &ClassIndex) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, rows) in &ix.by_object {
        for r in rows {
            if r.location.as_deref().is_some_and(|l| !l.is_empty())
                && !r.code.is_empty()
                && r.system.is_none()
                && !out.contains(&r.system_name)
            {
                out.push(r.system_name.clone());
            }
        }
    }
    out.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    out
}
/// `dictionaryCodes(w, name, ix)`: element id → one dictionary's entry, the element's own before its type's
pub fn dictionary_codes(ix: &ClassIndex, name: &str) -> Vec<(Id, Effective)> {
    let of = |id: Id| ix.rows(id).iter().find(|r| r.system_name == name && !r.code.is_empty());
    let mut ids: Vec<Id> = ix.by_object.iter().map(|(i, _)| *i).collect();
    for (i, _) in &ix.type_of {
        if !ids.iter().any(|x| id_key(*x) == id_key(*i)) {
            ids.push(*i);
        }
    }
    let mut out = Vec::new();
    for id in ids {
        let own = of(id);
        let r = own.or_else(|| ix.type_id(id).and_then(of));
        if let Some(r) = r {
            out.push((
                id,
                Effective { code: r.code.clone(), title: r.title.clone(), from: if own.is_some() { "element" } else { "type" } },
            ));
        }
    }
    out
}
/// `setDictionaryCode(w, id, dict, entry, { ix })`: give `id` the entry { code, name, uri } of the dictionary { name, version, organization, uri }. An
/// element carries one entry per dictionary: the one it had goes. → true when the file changed. The address is kept as the reference's Location.
pub fn set_dictionary_code(w: &mut W<'_>, id: Id, dict: &J, entry: &J, ix: Option<&ClassIndex>) -> R<bool> {
    let code = clean_code(get(entry, "code"));
    let title = clean_title(get(entry, "name"));
    let uri = slice16(&if truthy(get(entry, "uri")) { crate::jsv::sval(get(entry, "uri")) } else { String::new() }, 255);
    let name = clean_title(get(dict, "name"));
    if code.is_empty() || name.is_empty() {
        return Err(key_err("classify.err.system"));
    }
    let owned;
    let ix = match ix {
        Some(i) => i,
        None => {
            owned = classification_index(w);
            &owned
        }
    };
    let rows: Vec<CodeRef> = ix.rows(id).iter().filter(|r| r.system_name == name).cloned().collect();
    let version = slice16(&clean_title(get(dict, "version")), 80);
    if rows.len() == 1
        && rows[0].code == code
        && rows[0].location.as_deref() == Some(uri.as_str())
        && rows[0].edition.as_deref() == Some(version.as_str())
    {
        return Ok(false);
    }
    for r in &rows {
        unrelate(w, r.rel, id)?;
    }
    let cls = dictionary_line(w, dict)?;
    let mut reference: Option<Id> = None;
    for rid in w.api.ids("IFCCLASSIFICATIONREFERENCE", false) {
        let l = w.must(rid)?;
        if l.a("ReferencedSource").href().map(id_key) == Some(id_key(cls)) && ident_of(&l) == code && s_of(l.a("Location")) == uri {
            reference = Some(rid);
            break;
        }
    }
    let reference = match reference {
        Some(r) => r,
        None => {
            let ident = w.t("IFCIDENTIFIER", P::s(&code));
            let args = if w.v4 {
                vec![self::uri(w, &uri), ident, w.l(&title), JV::H(cls), JV::Null, JV::Null]
            } else {
                vec![self::uri(w, &uri), ident, w.l(&title), JV::H(cls)]
            };
            w.make("IFCCLASSIFICATIONREFERENCE", args)?
        }
    };
    for rid in w.api.ids("IFCRELASSOCIATESCLASSIFICATION", false) {
        let r = w.must(rid)?;
        if r.a("RelatingClassification").href().map(id_key) != Some(id_key(reference)) || r.a("Name").val().truthy() {
            continue;
        }
        append_related(w, rid, id)?;
        return Ok(true);
    }
    let args = vec![w.guid(), w.owner_history(), JV::Null, JV::Null, JV::L(vec![JV::H(id)]), JV::H(reference)];
    w.make("IFCRELASSOCIATESCLASSIFICATION", args)?;
    Ok(true)
}

/// `anyByGuid(w)`: GlobalId → id for any rooted line the tools did not draw (an imported beam, a type, a space). Built on first use.
#[derive(Default)]
pub struct AnyByGuid {
    map: Option<HashMap<String, Id>>,
}
impl AnyByGuid {
    pub fn get(&mut self, w: &mut W<'_>, guid: &str) -> R<Option<Id>> {
        if let Some(k) = w.by_guid(guid)? {
            return Ok(Some(k));
        }
        if self.map.is_none() {
            let mut map: HashMap<String, Id> = HashMap::new();
            for c in ["IFCELEMENT", "IFCTYPEOBJECT", "IFCSPATIALSTRUCTUREELEMENT", "IFCSPATIALELEMENT", "IFCANNOTATION"] {
                for id in w.api.ids(c, true) {
                    if let Some(x) = w.guid_of(id)?.filter(|x| !x.is_empty()) {
                        map.entry(x).or_insert(id);
                    }
                }
            }
            self.map = Some(map);
        }
        Ok(self.map.as_ref().and_then(|m| m.get(guid).copied()))
    }
}
