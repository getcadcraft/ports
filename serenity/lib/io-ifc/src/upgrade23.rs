//! upgrade23.js: an IFC2X3 (TC1) file as IFC4 (ADD2 TC1). Written from the two EXPRESS schema tables alone. Lines move to
//! the IFC4 attribute list by attribute NAME (new attributes left unset), renamed attributes are followed (ALIAS), and
//! the 2x3 values IFC4 holds differently are turned: dates that were entities (IfcCalendarDate, IfcLocalTime,
//! IfcDateAndTime) are ISO strings, a currency is a label, a single reference where IFC4 wants a list is wrapped, an
//! enumeration value IFC4 lacks becomes USERDEFINED / NOTDEFINED, document references point at the document that listed
//! them. Nothing is guessed and nothing is dropped without a note. `ok` false = the file was NOT converted.

use std::collections::{HashMap, HashSet};

use crate::conform::{MAX_ERRORS, conform};
use crate::model::{Id, IfcFile, id_key};
use crate::schema::{Entity, schema_for};
use crate::step::StepError;
use crate::upgrade::{Problem, js_num_any, set_header_schema};
use crate::value::{JsStr, Value};

/// 2x3 classes IFC4 dropped that have a stand-in → (stand-in, the ObjectType to keep the old name in).
pub const RETYPE: [(&str, &str, Option<&str>); 8] = [
    ("IFCANNOTATIONCURVEOCCURRENCE", "IFCSTYLEDITEM", None),
    ("IFCANNOTATIONFILLAREAOCCURRENCE", "IFCSTYLEDITEM", None),
    ("IFCANNOTATIONSURFACEOCCURRENCE", "IFCSTYLEDITEM", None),
    ("IFCANNOTATIONSYMBOLOCCURRENCE", "IFCSTYLEDITEM", None),
    ("IFCANNOTATIONTEXTOCCURRENCE", "IFCSTYLEDITEM", None),
    ("IFCPROJECTIONCURVE", "IFCSTYLEDITEM", None),
    ("IFCELECTRICALELEMENT", "IFCBUILDINGELEMENTPROXY", Some("ElectricalElement")),
    ("IFCEQUIPMENTELEMENT", "IFCBUILDINGELEMENTPROXY", Some("EquipmentElement")),
];

/// IFC4 class → (IFC4 attribute, the 2x3 attribute it continues).
pub const ALIAS: [(&str, &str, &str); 67] = [
    ("IFCACTIONREQUEST", "Identification", "RequestID"),
    ("IFCAPPROVAL", "TimeOfApproval", "ApprovalDateTime"),
    ("IFCAPPROVAL", "Status", "ApprovalStatus"),
    ("IFCAPPROVAL", "Level", "ApprovalLevel"),
    ("IFCAPPROVAL", "Qualifier", "ApprovalQualifier"),
    ("IFCASSET", "Identification", "AssetID"),
    ("IFCBLOBTEXTURE", "Mode", "TextureType"),
    ("IFCPIXELTEXTURE", "Mode", "TextureType"),
    ("IFCIMAGETEXTURE", "Mode", "TextureType"),
    ("IFCIMAGETEXTURE", "URLReference", "UrlReference"),
    ("IFCBOUNDARYEDGECONDITION", "TranslationalStiffnessByLengthX", "LinearStiffnessByLengthX"),
    ("IFCBOUNDARYEDGECONDITION", "TranslationalStiffnessByLengthY", "LinearStiffnessByLengthY"),
    ("IFCBOUNDARYEDGECONDITION", "TranslationalStiffnessByLengthZ", "LinearStiffnessByLengthZ"),
    ("IFCBOUNDARYFACECONDITION", "TranslationalStiffnessByAreaX", "LinearStiffnessByAreaX"),
    ("IFCBOUNDARYFACECONDITION", "TranslationalStiffnessByAreaY", "LinearStiffnessByAreaY"),
    ("IFCBOUNDARYFACECONDITION", "TranslationalStiffnessByAreaZ", "LinearStiffnessByAreaZ"),
    ("IFCBOUNDARYNODECONDITION", "TranslationalStiffnessX", "LinearStiffnessX"),
    ("IFCBOUNDARYNODECONDITION", "TranslationalStiffnessY", "LinearStiffnessY"),
    ("IFCBOUNDARYNODECONDITION", "TranslationalStiffnessZ", "LinearStiffnessZ"),
    ("IFCBOUNDARYNODECONDITIONWARPING", "TranslationalStiffnessX", "LinearStiffnessX"),
    ("IFCBOUNDARYNODECONDITIONWARPING", "TranslationalStiffnessY", "LinearStiffnessY"),
    ("IFCBOUNDARYNODECONDITIONWARPING", "TranslationalStiffnessZ", "LinearStiffnessZ"),
    ("IFCBUILDINGELEMENTPROXY", "PredefinedType", "CompositionType"),
    ("IFCCLASSIFICATIONREFERENCE", "Identification", "ItemReference"),
    ("IFCCOSTSCHEDULE", "Identification", "ID"),
    ("IFCCOSTVALUE", "Category", "CostType"),
    ("IFCDOCUMENTINFORMATION", "Identification", "DocumentId"),
    ("IFCDOCUMENTREFERENCE", "Identification", "ItemReference"),
    ("IFCEXTERNALLYDEFINEDHATCHSTYLE", "Identification", "ItemReference"),
    ("IFCEXTERNALLYDEFINEDSURFACESTYLE", "Identification", "ItemReference"),
    ("IFCEXTERNALLYDEFINEDTEXTFONT", "Identification", "ItemReference"),
    ("IFCINVENTORY", "PredefinedType", "InventoryType"),
    ("IFCLIBRARYINFORMATION", "Location", "LibraryReference"),
    ("IFCLIBRARYREFERENCE", "Identification", "ItemReference"),
    ("IFCORGANIZATION", "Identification", "Id"),
    ("IFCPERSON", "Identification", "Id"),
    ("IFCPERMIT", "Identification", "PermitID"),
    ("IFCPROJECTORDER", "Identification", "ID"),
    ("IFCTASK", "Identification", "TaskId"),
    ("IFCPROCEDURE", "Identification", "ProcedureID"),
    ("IFCPROCEDURE", "PredefinedType", "ProcedureType"),
    ("IFCPROCEDURE", "UserDefinedProcedureType", "UserDefinedProcedureType"),
    ("IFCWORKPLAN", "Identification", "Identifier"),
    ("IFCWORKPLAN", "PredefinedType", "WorkControlType"),
    ("IFCWORKPLAN", "UserDefinedControlType", "UserDefinedControlType"),
    ("IFCWORKSCHEDULE", "Identification", "Identifier"),
    ("IFCWORKSCHEDULE", "PredefinedType", "WorkControlType"),
    ("IFCWORKSCHEDULE", "UserDefinedControlType", "UserDefinedControlType"),
    ("IFCCONSTRUCTIONEQUIPMENTRESOURCE", "Identification", "ResourceIdentifier"),
    ("IFCCONSTRUCTIONMATERIALRESOURCE", "Identification", "ResourceIdentifier"),
    ("IFCCONSTRUCTIONPRODUCTRESOURCE", "Identification", "ResourceIdentifier"),
    ("IFCCREWRESOURCE", "Identification", "ResourceIdentifier"),
    ("IFCLABORRESOURCE", "Identification", "ResourceIdentifier"),
    ("IFCSUBCONTRACTRESOURCE", "Identification", "ResourceIdentifier"),
    ("IFCRAMP", "PredefinedType", "ShapeType"),
    ("IFCROOF", "PredefinedType", "ShapeType"),
    ("IFCSTAIR", "PredefinedType", "ShapeType"),
    ("IFCREINFORCINGBAR", "PredefinedType", "BarRole"),
    ("IFCRELCOVERSSPACES", "RelatingSpace", "RelatedSpace"),
    ("IFCSPACE", "PredefinedType", "InteriorOrExteriorSpace"),
    ("IFCSTAIRFLIGHT", "NumberOfRisers", "NumberOfRiser"),
    ("IFCSTRUCTURALLINEARACTION", "PredefinedType", "CausedBy"),
    ("IFCSTRUCTURALPLANARACTION", "PredefinedType", "CausedBy"),
    ("IFCSTRUCTURALLOADTEMPERATURE", "DeltaTConstant", "DeltaT_Constant"),
    ("IFCSTRUCTURALLOADTEMPERATURE", "DeltaTY", "DeltaT_Y"),
    ("IFCSTRUCTURALLOADTEMPERATURE", "DeltaTZ", "DeltaT_Z"),
    ("IFCTEXTUREMAP", "Maps", "TextureMaps"),
];

const DATES: [&str; 4] = ["IFCCALENDARDATE", "IFCLOCALTIME", "IFCDATEANDTIME", "IFCCOORDINATEDUNIVERSALTIMEOFFSET"];
const DROP_AFTER: [&str; 5] =
    ["IFCCALENDARDATE", "IFCLOCALTIME", "IFCDATEANDTIME", "IFCCOORDINATEDUNIVERSALTIMEOFFSET", "IFCDOCUMENTELECTRONICFORMAT"];

/// A 2x3 class, its stand-in and the ObjectType to keep its name in.
pub type Retype23 = (&'static str, &'static str, Option<&'static str>);

/// `upgrade23Plan()` → (RETYPE rows, ALIAS rows, the date classes).
pub fn upgrade23_plan() -> (Vec<Retype23>, Vec<crate::upgrade::RenameRow>, Vec<&'static str>) {
    (RETYPE.to_vec(), ALIAS.iter().copied().filter(|r| !r.0.is_empty()).collect(), DATES.to_vec())
}

fn alias_of(to_up: &str, attr: &str) -> Option<&'static str> {
    ALIAS.iter().find(|(c, a, _)| *c == to_up && *a == attr).map(|(_, _, o)| *o)
}

/// The counts of an IFC2X3 → IFC4 upgrade.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub retyped: usize,
    pub padded: usize,
    pub renamed: usize,
    pub dates: usize,
    pub dropped: usize,
    /// relationships left out (the JS adds `droppedRel` once there is one)
    pub dropped_rel: Option<usize>,
    /// required lists written empty (`emptied`)
    pub emptied: Option<usize>,
}

/// The result of [`upgrade_to_ifc4`].
#[derive(Clone, Debug)]
pub struct Upgraded4 {
    pub bytes: Vec<u8>,
    pub changed: usize,
    pub counts: Counts,
    pub problems: Vec<Problem>,
    pub ok: bool,
}

enum Plan {
    Unknown,
    Gone,
    Map(Box<MapPlan>),
}

struct MapPlan {
    to: String,
    keep: Option<&'static str>,
    same: bool,
    map: Vec<Option<usize>>,
    new_e: &'static Entity,
    old_e: &'static Entity,
    retype: bool,
}

/// `String(v)` of a raw value, the way the date builders see it.
fn js_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Num(n)) => js_num_any(*n),
        Some(Value::Str(s)) => s.lossy().into_owned(),
        Some(Value::Enum(_) | Value::Ref(_) | Value::Derived | Value::Typed(_)) => "[object Object]".into(),
        Some(Value::Bin(_)) => "[object Object]".into(),
        Some(Value::List(l)) => {
            l.iter().map(|x| if matches!(x, Value::Null) { String::new() } else { js_string(Some(x)) }).collect::<Vec<_>>().join(",")
        }
    }
}

fn pad(s: String, n: usize) -> String {
    let len = s.encode_utf16().count();
    if len >= n { s } else { format!("{}{s}", "0".repeat(n.saturating_sub(len))) }
}

/// `p2(n)`: `String(Math.trunc(n)).padStart(2, '0')` of a raw value.
fn p2(v: Option<&Value>) -> String {
    let n = match v {
        Some(Value::Num(n)) => *n,
        Some(Value::Null) => 0.0,
        Some(Value::Str(s)) => crate::util::js_number(&s.lossy()),
        _ => f64::NAN,
    };
    let t = if n.is_finite() { n.trunc() } else { n };
    pad(if t == 0.0 { "0".into() } else { js_num_any(t) }, 2)
}

struct Dates {
    text: HashMap<u64, Option<String>>,
}

impl Dates {
    fn of(&mut self, m: &IfcFile<'_>, id: Id, seen: &mut HashSet<u64>) -> Result<Option<String>, StepError> {
        if let Some(t) = self.text.get(&id_key(id)) {
            return Ok(t.clone());
        }
        if !seen.insert(id_key(id)) {
            return Ok(None);
        }
        let t = m.ty(id).map(str::to_string);
        let p = m.params(id)?.map(<[Value]>::to_vec);
        let mut s: Option<String> = None;
        if let Some(p) = p {
            match t.as_deref() {
                Some("IFCCALENDARDATE") => {
                    s = Some(format!("{}-{}-{}", pad(js_string(p.get(2)), 4), p2(p.get(1)), p2(p.first())));
                }
                Some("IFCLOCALTIME") => {
                    let min = match p.get(1) {
                        None | Some(Value::Null) => None,
                        x => x,
                    };
                    let sec = match p.get(2) {
                        Some(Value::Num(n)) => Some(Value::Num(*n)),
                        _ => None,
                    };
                    s = Some(format!(
                        "{}:{}:{}",
                        p2(p.first()),
                        if min.is_none() { "00".to_string() } else { p2(min) },
                        sec.as_ref().map_or_else(|| "00".to_string(), |v| p2(Some(v)))
                    ));
                }
                Some("IFCDATEANDTIME") => {
                    let d = match p.first().and_then(Value::as_ref_id) {
                        Some(r) => self.of(m, r, seen)?,
                        None => None,
                    };
                    let tm = match p.get(1).and_then(Value::as_ref_id) {
                        Some(r) => self.of(m, r, seen)?,
                        None => None,
                    };
                    s = d.filter(|d| !d.is_empty()).map(|d| match tm.filter(|t| !t.is_empty()) {
                        Some(t) => format!("{d}T{t}"),
                        None => format!("{d}T00:00:00"),
                    });
                }
                _ => {}
            }
        }
        self.text.insert(id_key(id), s.clone());
        Ok(s)
    }
}

fn is_date(m: &IfcFile<'_>, v: &Value) -> bool {
    v.as_ref_id().and_then(|r| m.ty(r)).is_some_and(|t| DATES.contains(&t))
}

/// `upgradeToIfc4(file, { check })`: an IFC2X3 file as IFC4 (the file is changed in place, as the JS does with an
/// `IfcFile` argument). `ok` false: the file was NOT converted (`bytes` are the file as it came).
pub fn upgrade_to_ifc4(m: &mut IfcFile<'_>, check: bool, time_stamp: Option<&str>) -> Result<Upgraded4, StepError> {
    let mut problems: Vec<Problem> = Vec::new();
    let mut counts = Counts::default();
    let note =
        |problems: &mut Vec<Problem>, code: &'static str, severity: &'static str, id: Option<Id>, cls: Option<&str>, text: String| {
            problems.push(Problem { code, severity, id, cls: cls.map(str::to_string), text });
        };
    if m.schema_name != "IFC2X3" {
        let ok = m.schema_name == "IFC4" || m.schema_name == "IFC4X3";
        return Ok(Upgraded4 { bytes: m.bytes().to_vec(), changed: 0, counts, problems, ok });
    }
    let source_errors = if check { conform(m, MAX_ERRORS)?.errors.len() } else { 0 };
    let from = m.schema;
    let to = schema_for("IFC4").0;

    let mut dates = Dates { text: HashMap::new() };
    // a document reference points at the document that listed it (IFC4: ReferencedDocument)
    let mut doc_of: HashMap<u64, Id> = HashMap::new();
    let mut ref_loc: HashMap<u64, JsStr> = HashMap::new();
    let di_refs = from.entity("IFCDOCUMENTINFORMATION").and_then(|e| e.attr_index("DocumentReferences"));
    for id in m.of_type("IFCDOCUMENTINFORMATION", false) {
        if let Some(Value::List(refs)) = m.params(id)?.and_then(|p| di_refs.and_then(|k| p.get(k))) {
            for r in refs.iter() {
                if let Some(rid) = r.as_ref_id() {
                    doc_of.insert(id_key(rid), id);
                }
            }
        }
    }
    for id in m.of_type("IFCDOCUMENTREFERENCE", false) {
        if let Some(Value::Str(l)) = m.params(id)?.and_then(|p| p.first()) {
            ref_loc.insert(id_key(id), l.clone());
        }
    }

    let mut plans: HashMap<String, Plan> = HashMap::new();
    let mut doomed: Vec<Id> = Vec::new();
    for id in m.ids() {
        let up = match m.ty(id) {
            None | Some("") => continue,
            Some(t) => t.to_string(),
        };
        if DROP_AFTER.contains(&up.as_str()) {
            doomed.push(id);
            continue;
        }
        if !plans.contains_key(&up) {
            let old_e = from.entity(&up);
            let rt = RETYPE.iter().find(|r| r.0 == up);
            let to_up: &str = rt.map_or(up.as_str(), |r| r.1);
            let new_e = to.entity(to_up);
            let plan = match (old_e, new_e) {
                (None, _) => Plan::Unknown,
                (Some(_), None) => Plan::Gone,
                (Some(old_e), Some(new_e)) => {
                    let map: Vec<Option<usize>> = new_e
                        .attrs
                        .iter()
                        .map(|a| old_e.attr_index(&a.name).or_else(|| alias_of(to_up, &a.name).and_then(|o| old_e.attr_index(o))))
                        .collect();
                    let same = rt.is_none()
                        && map.len() == old_e.attrs.len()
                        && map.iter().enumerate().all(|(i, k)| *k == Some(i))
                        && new_e.attrs.iter().all(|a| old_e.derived.contains(&a.name) == new_e.derived.contains(&a.name))
                        && new_e
                            .attrs
                            .iter()
                            .zip(old_e.attrs.iter())
                            .all(|(a, o)| o.t.base == a.t.base && o.t.agg == a.t.agg && o.t.tname == a.t.tname);
                    Plan::Map(Box::new(MapPlan {
                        to: to_up.to_string(),
                        keep: rt.and_then(|r| r.2),
                        same,
                        map,
                        new_e,
                        old_e,
                        retype: rt.is_some() || to_up != up,
                    }))
                }
            };
            plans.insert(up.clone(), plan);
        }
        let plan = match plans.get(&up) {
            Some(Plan::Unknown) => {
                note(&mut problems, "upgrade.unknown", "warning", Some(id), Some(&up), "Not an IFC2X3 class: left as written.".into());
                continue;
            }
            Some(Plan::Gone) => {
                note(
                    &mut problems,
                    "upgrade.gone",
                    "error",
                    Some(id),
                    Some(&up),
                    format!("{up} has no IFC4 equivalent: the file is not converted."),
                );
                continue;
            }
            Some(Plan::Map(p)) => p,
            None => continue,
        };
        if plan.same && !up.starts_with("IFCDOCUMENT") {
            // lines that are the same class and list can still hold a date entity or a currency
            let p0 = m.params(id)?;
            if !p0.is_some_and(|p| p.iter().any(|v| is_date(m, v))) {
                continue;
            }
        }
        let Some(params) = m.params(id)?.map(<[Value]>::to_vec) else { continue };
        let (new_e, old_e): (&Entity, &Entity) = (plan.new_e, plan.old_e);
        let ne: &str = &new_e.name;
        let mut drop_rel = false;
        let mut out: Vec<Value> = Vec::with_capacity(new_e.attrs.len());
        for (i, a) in new_e.attrs.iter().enumerate() {
            if new_e.derived.contains(&a.name) {
                out.push(Value::Derived);
                continue;
            }
            let mut v: Value = plan.map.get(i).copied().flatten().and_then(|k| params.get(k)).cloned().unwrap_or(Value::Null);
            if v == Value::Derived {
                v = Value::Null;
            }
            // document reference / information keep their links in IFC4
            if plan.to == "IFCDOCUMENTREFERENCE" && &*a.name == "ReferencedDocument" {
                v = doc_of.get(&id_key(id)).map_or(Value::Null, |d| Value::Ref(*d));
            }
            if plan.to == "IFCDOCUMENTINFORMATION" && &*a.name == "Location" {
                let refs = old_e.attr_index("DocumentReferences").and_then(|k| params.get(k));
                let first = match refs {
                    Some(Value::List(l)) => l.iter().find_map(Value::as_ref_id),
                    _ => None,
                };
                v = first.and_then(|f| ref_loc.get(&id_key(f))).map_or(Value::Null, |s| Value::Str(s.clone()));
            }
            if plan.to == "IFCDOCUMENTINFORMATION" && &*a.name == "ElectronicFormat" {
                v = Value::Null;
            }
            let t = &a.t;
            // a date entity → text (or a typed value where the attribute is a select)
            if is_date(m, &v) {
                let r = v.as_ref_id().unwrap_or(0.0);
                match dates.of(m, r, &mut HashSet::new())? {
                    None => {
                        note(
                            &mut problems,
                            "upgrade.date",
                            "warning",
                            Some(id),
                            Some(ne),
                            format!("{ne}.{}: a date that could not be read was left unset.", a.name),
                        );
                        v = Value::Null;
                    }
                    Some(s) => {
                        counts.dates = counts.dates.saturating_add(1);
                        v = if &*t.base == "S" {
                            let kind = if s.contains('T') { "IFCDATETIME" } else { "IFCDATE" };
                            Value::Typed(Box::new((kind.into(), Value::Str(JsStr::Utf8(s.into())))))
                        } else {
                            Value::Str(JsStr::Utf8(s.into()))
                        };
                    }
                }
            } else if v.as_ref_id().and_then(|r| m.ty(r)) == Some("IFCDOCUMENTELECTRONICFORMAT") {
                v = Value::Null;
            }
            // an enumeration value where IFC4 has a label (IfcMonetaryUnit.Currency)
            if let Value::Enum(e) = &v
                && !e.is_empty()
                && &*t.base == "s"
            {
                v = Value::Str(JsStr::Utf8(e.clone()));
            }
            // one reference where IFC4 wants a list
            if v != Value::Null && t.agg > 0 && !matches!(v, Value::List(_)) {
                v = Value::List(vec![v].into_boxed_slice());
            }
            if t.agg == 0
                && &*t.base != "S"
                && let Value::List(l) = &v
                && l.len() == 1
                && let Some(x) = l.first()
            {
                v = x.clone();
            }
            if let Value::Num(n) = v
                && t.agg == 0
                && &*t.base == "i"
            {
                v = Value::Num(crate::jsmath::round(n));
            }
            // the old class name is kept where the new class is a stand-in
            if let Some(k) = plan.keep
                && &*a.name == "ObjectType"
                && v == Value::Null
            {
                v = Value::Str(JsStr::Utf8(k.into()));
            }
            if v == Value::Null && !t.opt {
                let en = if &*t.base == "e" { t.tname.as_deref().and_then(|n| to.type_members(n)) } else { None };
                if en.is_some_and(|m| m.split(';').any(|x| x == "NOTDEFINED")) {
                    v = Value::Enum("NOTDEFINED".into());
                } else if t.agg > 0 {
                    v = Value::List(Vec::new().into_boxed_slice());
                    counts.emptied = Some(counts.emptied.unwrap_or(0).saturating_add(1));
                } else if to.is_a(&plan.to, "IFCRELATIONSHIP") {
                    drop_rel = true;
                } else {
                    note(
                        &mut problems,
                        "upgrade.required",
                        "error",
                        Some(id),
                        Some(ne),
                        format!("{ne}.{} is required in IFC4 and the IFC2X3 line has no value for it.", a.name),
                    );
                }
            }
            if let Value::Enum(e) = &v
                && !e.is_empty()
                && &*t.base == "e"
                && let Some(tn) = t.tname.as_deref()
                && let Some(members) = to.type_members(tn)
            {
                let ok: HashSet<&str> = members.split(';').collect();
                if !ok.contains(&**e) {
                    if ok.contains("USERDEFINED") {
                        note(
                            &mut problems,
                            "upgrade.enum",
                            "warning",
                            Some(id),
                            Some(ne),
                            format!("{ne}.{} {e} is not an IFC4 value: written USERDEFINED.", a.name),
                        );
                        v = Value::Enum("USERDEFINED".into());
                    } else if ok.contains("NOTDEFINED") {
                        note(
                            &mut problems,
                            "upgrade.enum",
                            "warning",
                            Some(id),
                            Some(ne),
                            format!("{ne}.{} {e} is not an IFC4 value: written NOTDEFINED.", a.name),
                        );
                        v = Value::Enum("NOTDEFINED".into());
                    } else {
                        note(
                            &mut problems,
                            "upgrade.enum",
                            "warning",
                            Some(id),
                            Some(ne),
                            format!("{ne}.{} {e} is not an IFC4 value: left unset.", a.name),
                        );
                        v = Value::Null;
                    }
                }
            }
            out.push(v);
        }
        if drop_rel {
            doomed.push(id);
            counts.dropped_rel = Some(counts.dropped_rel.unwrap_or(0).saturating_add(1));
            continue;
        }
        if plan.retype {
            counts.retyped = counts.retyped.saturating_add(1);
        } else if new_e.attrs.len() > old_e.attrs.len() {
            counts.padded = counts.padded.saturating_add(1);
        } else {
            counts.renamed = counts.renamed.saturating_add(1);
        }
        let lost: Vec<&str> = old_e
            .attrs
            .iter()
            .enumerate()
            .filter(|(k, a)| !plan.map.contains(&Some(*k)) && !old_e.derived.contains(&a.name))
            .map(|(_, a)| &*a.name)
            .collect();
        if !lost.is_empty() && plan.retype {
            note(
                &mut problems,
                "upgrade.lost",
                "info",
                Some(id),
                Some(ne),
                format!("{up} → {ne}: {} is not carried over.", lost.join(", ")),
            );
        }
        let to_name = plan.to.clone();
        m.set(id, &to_name, out)?;
    }
    for id in doomed {
        m.remove(id);
        counts.dropped = counts.dropped.saturating_add(1);
    }
    if let Some(n) = counts.dropped_rel {
        note(
            &mut problems,
            "upgrade.droprel",
            "info",
            None,
            None,
            format!(
                "{n} relationship(s) with no related element were left out: IFC4 requires one (IfcRelSpaceBoundary.RelatedBuildingElement)."
            ),
        );
    }
    if let Some(n) = counts.emptied {
        note(
            &mut problems,
            "upgrade.emptyset",
            "info",
            None,
            None,
            format!("{n} required list(s) the source left unset were written empty."),
        );
    }
    if problems.iter().any(|p| p.severity == "error") {
        return Ok(Upgraded4 { bytes: m.bytes().to_vec(), changed: 0, counts, problems, ok: false });
    }

    m.schema = to;
    m.schema_name = to.name;
    m.ix.schema = JsStr::Utf8("IFC4".into());
    set_header_schema(m, "IFC4");
    let mut georef = false;
    for id in m.of_type("IFCPROPERTYSET", false) {
        if let Some(Value::Str(s)) = m.params(id)?.and_then(|p| p.get(2)) {
            let s = s.lossy();
            if s == "ePSet_MapConversion" || s == "ePSet_ProjectedCRS" {
                georef = true;
                break;
            }
        }
    }
    if georef {
        note(
            &mut problems,
            "upgrade.georef",
            "info",
            None,
            Some("IfcPropertySet"),
            "The georeferencing (ePSet_MapConversion / ePSet_ProjectedCRS) is kept as the property sets it was; IFC4 has IfcMapConversion for it, which this does not write.".into(),
        );
    }
    let bytes = m.save(time_stamp)?;
    if check {
        let after_file = IfcFile::open(&bytes)?;
        let after = conform(&after_file, MAX_ERRORS)?;
        if after.errors.len() > source_errors {
            for e in after.errors.iter().take(20) {
                note(
                    &mut problems,
                    "upgrade.invalid",
                    "error",
                    Some(e.id),
                    Some(&e.cls),
                    format!("The IFC4 result would not match the IFC4 schema: {}", e.text),
                );
            }
            return Ok(Upgraded4 { bytes: m.bytes().to_vec(), changed: 0, counts, problems, ok: false });
        }
    }
    let changed =
        [counts.retyped, counts.padded, counts.renamed, counts.dates, counts.dropped].iter().fold(0usize, |a, b| a.saturating_add(*b));
    Ok(Upgraded4 { bytes, changed, counts, problems, ok: true })
}
