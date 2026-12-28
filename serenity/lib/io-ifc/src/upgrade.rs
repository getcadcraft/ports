//! upgrade.js: an IFC4 (ADD2 TC1) file as IFC4X3_ADD2. Written from the two EXPRESS schema tables alone: IFC4X3 is IFC4
//! plus new classes, so an IFC4 file becomes a valid 4.3 file by moving each line to the 4.3 attribute list by attribute
//! NAME (new attributes left unset, renamed ones followed), turning the 14 classes 4.3 dropped into the class that
//! replaced them, and flattening IfcPresentationStyleAssignment. A value the 4.3 schema cannot hold is named in
//! `problems`, never silently dropped. Lines the upgrade does not touch are copied byte for byte.
//!
//! [`upgrade_to_ifc43`] takes the open file (the JS takes bytes or a file; open the bytes first) and edits it in place,
//! as the JS does with an `IfcFile` argument.

use std::collections::{HashMap, HashSet};

use crate::model::{Id, IfcFile, id_key};
use crate::schema::{Entity, schema_for};
use crate::step::StepError;
use crate::value::{JsStr, Value};
use crate::write::js_num;

/// The IFC4 classes IFC4X3 dropped, and what replaced them (same attributes by name).
pub const RETYPE: [(&str, &str); 13] = [
    ("IFCBEAMSTANDARDCASE", "IFCBEAM"),
    ("IFCCOLUMNSTANDARDCASE", "IFCCOLUMN"),
    ("IFCDOORSTANDARDCASE", "IFCDOOR"),
    ("IFCMEMBERSTANDARDCASE", "IFCMEMBER"),
    ("IFCOPENINGSTANDARDCASE", "IFCOPENINGELEMENT"),
    ("IFCPLATESTANDARDCASE", "IFCPLATE"),
    ("IFCSLABELEMENTEDCASE", "IFCSLAB"),
    ("IFCSLABSTANDARDCASE", "IFCSLAB"),
    ("IFCWALLELEMENTEDCASE", "IFCWALL"),
    ("IFCWINDOWSTANDARDCASE", "IFCWINDOW"),
    ("IFCDOORSTYLE", "IFCDOORTYPE"),
    ("IFCWINDOWSTYLE", "IFCWINDOWTYPE"),
    ("IFCPROXY", "IFCBUILDINGELEMENTPROXY"),
];

/// 4.3 class → (4.3 attribute, the IFC4 attribute it continues).
pub const RENAME: [(&str, &str, &str); 14] = [
    ("IFCCLASSIFICATION", "Specification", "Location"),
    ("IFCCOMPLEXPROPERTY", "Specification", "Description"),
    ("IFCPROPERTYBOUNDEDVALUE", "Specification", "Description"),
    ("IFCPROPERTYENUMERATEDVALUE", "Specification", "Description"),
    ("IFCPROPERTYLISTVALUE", "Specification", "Description"),
    ("IFCPROPERTYREFERENCEVALUE", "Specification", "Description"),
    ("IFCPROPERTYSINGLEVALUE", "Specification", "Description"),
    ("IFCPROPERTYTABLEVALUE", "Specification", "Description"),
    ("IFCCURVESTYLEFONTANDSCALING", "CurveStyleFont", "CurveFont"),
    ("IFCFILLAREASTYLE", "ModelOrDraughting", "ModelorDraughting"),
    ("IFCMATERIALRELATIONSHIP", "MaterialExpression", "Expression"),
    ("IFCSTRUCTURALCURVECONNECTION", "AxisDirection", "Axis"),
    ("IFCWORKTIME", "StartDate", "Start"),
    ("IFCWORKTIME", "FinishDate", "Finish"),
];

/// A class and its replacement.
pub type Retype = (&'static str, &'static str);
/// A class, its 4.3 attribute and the IFC4 attribute it continues.
pub type RenameRow = (&'static str, &'static str, &'static str);

/// `upgradePlan()` → (RETYPE, RENAME rows).
pub fn upgrade_plan() -> (Vec<Retype>, Vec<RenameRow>) {
    (RETYPE.to_vec(), RENAME.to_vec())
}

fn renamed(to_up: &str, attr: &str) -> Option<&'static str> {
    RENAME.iter().find(|(c, a, _)| *c == to_up && *a == attr).map(|(_, _, o)| *o)
}

/// One finding of an upgrade: `{ code, severity, id, cls, text }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub code: &'static str,
    pub severity: &'static str,
    pub id: Option<Id>,
    pub cls: Option<String>,
    pub text: String,
}

fn note(problems: &mut Vec<Problem>, code: &'static str, severity: &'static str, id: Option<Id>, cls: Option<&str>, text: String) {
    problems.push(Problem { code, severity, id, cls: cls.map(str::to_string), text });
}

/// What an upgrade changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub retyped: usize,
    pub padded: usize,
    pub renamed: usize,
    pub flattened: usize,
    pub dropped: usize,
    /// IFCCOUNTMEASURE values made whole (the JS adds `counts.counts` only once there is one)
    pub counts: Option<usize>,
}

/// The result of [`upgrade_to_ifc43`].
#[derive(Clone, Debug)]
pub struct Upgraded {
    pub bytes: Vec<u8>,
    pub changed: usize,
    pub counts: Counts,
    pub problems: Vec<Problem>,
}

fn is_ref(v: &Value) -> Option<f64> {
    v.as_ref_id()
}

/// `linesWith(m, needle)`: ids of the lines whose text holds `needle` (one pass over the bytes; the records are in file
/// order, so a binary search finds the line), then the written lines that hold a typed IFCCOUNTMEASURE.
pub fn lines_with(m: &IfcFile<'_>, needle: &str) -> Vec<Id> {
    let b = m.bytes();
    let pat = needle.as_bytes();
    let mut out: Vec<Id> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    if let Some(&first) = pat.first() {
        let ix = &m.ix;
        let mut i = 0usize;
        while i < b.len() {
            let Some(off) = b.get(i..).and_then(|s| s.iter().position(|&c| c == first)) else { break };
            let at_byte = i.saturating_add(off);
            i = at_byte.saturating_add(1);
            if b.get(at_byte..).is_none_or(|s| !s.starts_with(pat)) {
                continue;
            }
            let pos = i64::try_from(at_byte).unwrap_or(i64::MAX);
            // last record whose start is <= pos
            let (mut lo, mut hi, mut at) = (0usize, ix.count, None);
            while lo < hi {
                let mid = lo.saturating_add(hi.saturating_sub(lo) / 2);
                if ix.starts.get(mid).is_some_and(|s| *s <= pos) {
                    at = Some(mid);
                    lo = mid.saturating_add(1);
                } else {
                    hi = mid;
                }
            }
            if let Some(a) = at
                && ix.ends.get(a).is_some_and(|e| pos < *e)
                && let Some(&id) = ix.ids.get(a)
            {
                let id = f64::from(id);
                if seen.insert(id_key(id)) {
                    out.push(id);
                }
            }
        }
    }
    let mut edited: Vec<&crate::model::Edit> = m.edits.values().filter(|e| e.params.iter().any(has_count_measure)).collect();
    edited.sort_by(|a, b| a.id.partial_cmp(&b.id).unwrap_or(std::cmp::Ordering::Equal));
    for e in edited {
        if seen.insert(id_key(e.id)) {
            out.push(e.id);
        }
    }
    out
}

fn has_count_measure(v: &Value) -> bool {
    match v {
        Value::Typed(t) => &*t.0 == "IFCCOUNTMEASURE" || has_count_measure(&t.1),
        Value::List(l) => l.iter().any(has_count_measure),
        _ => false,
    }
}

/// JS `Math.round(x)` of any raw value (a number, null as 0, text read as a number, the rest NaN).
pub(crate) fn round_any(v: &Value) -> f64 {
    match v {
        Value::Num(n) => crate::jsmath::round(*n),
        Value::Null => 0.0,
        Value::Str(s) => crate::jsmath::round(crate::util::js_number(&s.lossy())),
        _ => f64::NAN,
    }
}

enum Plan {
    Unknown,
    Gone,
    Map(Box<MapPlan>),
}

struct MapPlan {
    to: String,
    same: bool,
    map: Vec<Option<usize>>,
    fix: Vec<Option<&'static str>>,
    new_e: &'static Entity,
    old_e: &'static Entity,
    lost: Vec<String>,
    retype: bool,
}

fn enum_ok_set(members: &str) -> HashSet<&str> {
    members.split(';').collect()
}

/// `upgradeToIfc43(file)`: an IFC4 file as IFC4X3_ADD2 (the file is changed in place; `time_stamp` renews FILE_NAME's
/// time stamp as `save()` does). Already IFC4X3 → unchanged; IFC2X3 → refused with problem `upgrade.from2x3`.
pub fn upgrade_to_ifc43(m: &mut IfcFile<'_>, time_stamp: Option<&str>) -> Result<Upgraded, StepError> {
    let mut problems: Vec<Problem> = Vec::new();
    let mut counts = Counts::default();
    if m.schema_name == "IFC4X3" {
        return Ok(Upgraded { bytes: m.bytes().to_vec(), changed: 0, counts, problems });
    }
    if m.schema_name != "IFC4" {
        note(
            &mut problems,
            "upgrade.from2x3",
            "error",
            None,
            None,
            "An IFC2X3 file cannot be moved to IFC 4.3 in one step: save it as IFC4 first.".into(),
        );
        return Ok(Upgraded { bytes: m.bytes().to_vec(), changed: 0, counts, problems });
    }
    let from = m.schema;
    let to = schema_for("IFC4X3").0;

    // IfcPresentationStyleAssignment(Styles) is gone: the styles it held are listed where it was used (IfcStyledItem.Styles)
    let mut psa: HashMap<u64, Vec<Value>> = HashMap::new();
    for id in m.of_type("IFCPRESENTATIONSTYLEASSIGNMENT", false) {
        let list: Vec<Value> = match m.params(id)?.and_then(|p| p.first()) {
            Some(Value::List(l)) => l.to_vec(),
            _ => Vec::new(),
        };
        let refs: Vec<Value> = list.iter().filter(|v| is_ref(v).is_some()).cloned().collect();
        let has_null = list.iter().any(|s| is_ref(s).is_none());
        psa.insert(id_key(id), refs);
        if has_null {
            note(
                &mut problems,
                "upgrade.nullstyle",
                "info",
                Some(id),
                Some("IfcPresentationStyleAssignment"),
                "A null style (IfcNullStyle) was left out of a style list: 4.3 has no such value.".into(),
            );
        }
    }

    let mut plans: HashMap<String, Plan> = HashMap::new();
    let mut doomed: Vec<Id> = Vec::new();
    for id in m.ids() {
        let up = match m.ty(id) {
            None | Some("") => continue, // a complex instance: left as written
            Some(t) => t.to_string(),
        };
        if up == "IFCPRESENTATIONSTYLEASSIGNMENT" {
            doomed.push(id);
            continue;
        }
        if !plans.contains_key(&up) {
            let old_e = from.entity(&up);
            let to_up = RETYPE.iter().find(|(a, _)| *a == up).map_or(up.as_str(), |(_, b)| b);
            let new_e = to.entity(to_up);
            let plan = match (old_e, new_e) {
                (None, _) => Plan::Unknown,
                (Some(_), None) => Plan::Gone,
                (Some(old_e), Some(new_e)) => {
                    let map: Vec<Option<usize>> = new_e
                        .attrs
                        .iter()
                        .map(|a| old_e.attr_index(&a.name).or_else(|| renamed(to_up, &a.name).and_then(|o| old_e.attr_index(o))))
                        .collect();
                    let fix: Vec<Option<&'static str>> = new_e
                        .attrs
                        .iter()
                        .enumerate()
                        .map(|(i, a)| {
                            let k = (*map.get(i)?)?;
                            let o = &old_e.attrs.get(k)?.t;
                            let t = &a.t;
                            let (ob, tb) = (&*o.base, &*t.base);
                            if o.agg == 0 && t.agg == 0 && (ob == "n" || ob == "r") && tb == "i" {
                                Some("int")
                            } else if o.agg == 0 && t.agg == 0 && ob == "e" && tb == "b" {
                                Some("null")
                            } else if o.agg == 0 && t.agg == 0 && ob == "r" && tb == "S" && o.tname.as_deref() == Some("IFCPARAMETERVALUE")
                            {
                                Some("param")
                            } else {
                                None
                            }
                        })
                        .collect();
                    let same = to_up == up
                        && map.len() == old_e.attrs.len()
                        && map.iter().enumerate().all(|(i, k)| *k == Some(i))
                        && fix.iter().all(Option::is_none)
                        && new_e.attrs.iter().all(|a| old_e.derived.contains(&a.name) == new_e.derived.contains(&a.name));
                    let lost: Vec<String> = old_e
                        .attrs
                        .iter()
                        .enumerate()
                        .filter(|(k, a)| !map.contains(&Some(*k)) && !old_e.derived.contains(&a.name))
                        .map(|(_, a)| a.name.to_string())
                        .collect();
                    Plan::Map(Box::new(MapPlan { to: to_up.to_string(), same, map, fix, new_e, old_e, lost, retype: to_up != up }))
                }
            };
            plans.insert(up.clone(), plan);
        }
        let plan = match plans.get(&up) {
            Some(Plan::Unknown) => {
                note(&mut problems, "upgrade.unknown", "warning", Some(id), Some(&up), "Not an IFC4 class: left as written.".into());
                continue;
            }
            Some(Plan::Gone) => {
                note(&mut problems, "upgrade.gone", "error", Some(id), Some(&up), format!("{up} has no IFC 4.3 equivalent."));
                continue;
            }
            Some(Plan::Map(p)) => p,
            None => continue,
        };
        if plan.same && up != "IFCSTYLEDITEM" && up != "IFCPRESENTATIONLAYERWITHSTYLE" {
            continue;
        }
        let Some(mut params) = m.params(id)?.map(<[Value]>::to_vec) else { continue };
        let rewrite_at = |params: &mut Vec<Value>, k: usize, flattened: &mut usize| {
            if let Some(Value::List(l)) = params.get(k) {
                let mut out: Vec<Value> = Vec::new();
                for v in l.iter() {
                    match v.as_ref_id().and_then(|r| psa.get(&id_key(r))) {
                        Some(list) => {
                            *flattened = flattened.saturating_add(1);
                            out.extend(list.iter().cloned());
                        }
                        None => out.push(v.clone()),
                    }
                }
                if let Some(slot) = params.get_mut(k) {
                    *slot = Value::List(out.into_boxed_slice());
                }
            }
        };
        if up == "IFCSTYLEDITEM" {
            rewrite_at(&mut params, 1, &mut counts.flattened);
        }
        if up == "IFCPRESENTATIONLAYERWITHSTYLE" {
            rewrite_at(&mut params, 7, &mut counts.flattened);
        }
        if plan.same {
            m.set(id, &up, params)?;
            continue;
        }
        let mut out: Vec<Value> = Vec::with_capacity(plan.new_e.attrs.len());
        for (i, a) in plan.new_e.attrs.iter().enumerate() {
            if plan.new_e.derived.contains(&a.name) {
                out.push(Value::Derived);
                continue;
            }
            let k = plan.map.get(i).copied().flatten();
            let mut v: Value = k.and_then(|k| params.get(k)).cloned().unwrap_or(Value::Null);
            if v == Value::Derived {
                v = Value::Null;
            }
            let ne: &str = &plan.new_e.name;
            match plan.fix.get(i).copied().flatten() {
                Some("int") => match &v {
                    Value::Num(n) => {
                        if n.fract() != 0.0 || n.is_nan() {
                            note(
                                &mut problems,
                                "upgrade.count",
                                "warning",
                                Some(id),
                                Some(ne),
                                format!("{ne}.{} {} is not a whole number: 4.3 counts are integers, rounded.", a.name, js_num_any(*n)),
                            );
                        }
                        v = Value::Num(crate::jsmath::round(*n));
                    }
                    Value::Typed(t) => v = Value::Typed(Box::new((t.0.clone(), Value::Num(round_any(&t.1))))),
                    _ => {}
                },
                Some("null") => v = Value::Null,
                Some("param") => {
                    if let Value::Num(_) = v {
                        v = Value::Typed(Box::new(("IFCPARAMETERVALUE".into(), v)));
                    }
                }
                _ => {}
            }
            if v == Value::Null && !a.t.opt {
                let en = if &*a.t.base == "e" { a.t.tname.as_deref().and_then(|t| to.type_members(t)) } else { None };
                if en.is_some_and(|m| m.split(';').any(|x| x == "NOTDEFINED")) {
                    v = Value::Enum("NOTDEFINED".into());
                } else {
                    note(
                        &mut problems,
                        "upgrade.required",
                        "error",
                        Some(id),
                        Some(ne),
                        format!("{ne}.{} is required in IFC 4.3 and the IFC4 line has no value for it.", a.name),
                    );
                }
            }
            if let Value::Enum(e) = &v
                && !e.is_empty()
                && &*a.t.base == "e"
                && let Some(tn) = a.t.tname.as_deref()
            {
                let ok = to.type_members(tn).map(enum_ok_set);
                if let Some(ok) = ok
                    && !ok.contains(&**e)
                {
                    if ok.contains("USERDEFINED") {
                        note(
                            &mut problems,
                            "upgrade.enum",
                            "warning",
                            Some(id),
                            Some(ne),
                            format!("{ne}.{} {e} is not a 4.3 value: written USERDEFINED.", a.name),
                        );
                        v = Value::Enum("USERDEFINED".into());
                    } else {
                        note(
                            &mut problems,
                            "upgrade.enum",
                            "warning",
                            Some(id),
                            Some(ne),
                            format!("{ne}.{} {e} is not a 4.3 value: left unset.", a.name),
                        );
                        v = Value::Null;
                    }
                }
            }
            out.push(v);
        }
        if plan.retype {
            counts.retyped = counts.retyped.saturating_add(1);
        } else if plan.new_e.attrs.len() > plan.old_e.attrs.len() {
            counts.padded = counts.padded.saturating_add(1);
        } else {
            counts.renamed = counts.renamed.saturating_add(1);
        }
        let ne_name: &str = &plan.new_e.name;
        if !plan.lost.is_empty() && plan.retype {
            note(
                &mut problems,
                "upgrade.lost",
                "info",
                Some(id),
                Some(ne_name),
                format!("{up} → {}: {} is not carried over.", plan.new_e.name, plan.lost.join(", ")),
            );
        }
        let to_name = plan.to.clone();
        m.set(id, &to_name, out)?;
    }
    for id in doomed {
        m.remove(id);
        counts.dropped = counts.dropped.saturating_add(1);
    }

    // IfcCountMeasure is an INTEGER in 4.3 (a NUMBER in IFC4): IFCCOUNTMEASURE(4.) inside any line becomes (4)
    for id in lines_with(m, "IFCCOUNTMEASURE(") {
        let up = match m.ty(id) {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => continue,
        };
        let Some(p) = m.params(id)?.map(<[Value]>::to_vec) else { continue };
        let mut changed = false;
        let q: Vec<Value> = p
            .iter()
            .map(|v| {
                let (n, c) = to_int(v, &mut counts.counts);
                changed |= c;
                n
            })
            .collect();
        if changed {
            m.set(id, &up, q)?;
        }
    }

    // the file now speaks 4.3: its schema table, header, and a styled item needs at least one style
    m.schema = to;
    m.schema_name = to.name;
    m.ix.schema = JsStr::Utf8("IFC4X3_ADD2".into());
    set_header_schema(m, "IFC4X3_ADD2");
    let bytes = m.save(time_stamp)?;
    let changed =
        [counts.retyped, counts.padded, counts.renamed, counts.flattened, counts.dropped].iter().fold(0usize, |a, b| a.saturating_add(*b));
    Ok(Upgraded { bytes, changed, counts, problems })
}

/// `m.header.raw = { ...m.header.raw, FILE_SCHEMA: [[name]] }`
pub(crate) fn set_header_schema(m: &mut IfcFile<'_>, name: &str) {
    let val = vec![Value::List(vec![Value::Str(JsStr::Utf8(name.into()))].into_boxed_slice())];
    let raw = &mut m.ix.header.raw;
    match raw.iter_mut().find(|(k, _)| k == "FILE_SCHEMA") {
        Some(slot) => slot.1 = val,
        None => raw.push(("FILE_SCHEMA".into(), val)),
    }
}

/// A number as JS writes it in a string (NaN, Infinity included).
pub(crate) fn js_num_any(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else {
        js_num(n)
    }
}

/// `toInt`: IFCCOUNTMEASURE values rounded; → (value, changed).
fn to_int(v: &Value, counter: &mut Option<usize>) -> (Value, bool) {
    match v {
        Value::List(l) => {
            let mut ch = false;
            let o: Vec<Value> = l
                .iter()
                .map(|x| {
                    let (y, c) = to_int(x, counter);
                    ch |= c;
                    y
                })
                .collect();
            if ch { (Value::List(o.into_boxed_slice()), true) } else { (v.clone(), false) }
        }
        Value::Typed(t) => {
            if &*t.0 == "IFCCOUNTMEASURE"
                && let Value::Num(n) = t.1
            {
                *counter = Some(counter.unwrap_or(0).saturating_add(1));
                return (Value::Typed(Box::new((t.0.clone(), Value::Num(crate::jsmath::round(n))))), true);
            }
            let (inner, c) = to_int(&t.1, counter);
            if c { (Value::Typed(Box::new((t.0.clone(), inner))), true) } else { (v.clone(), false) }
        }
        _ => (v.clone(), false),
    }
}
