//! type-values.js (MW.809): the named formulas a door, window or wall type keeps ("clear area = width * height"), the property set that
//! carries them (`CadCraft_TypeValues` on the project), and working each formula out for one element's sizes. The formulas go through the
//! formula engine ([`crate::formula`], the shared `tables/formula.js`); nothing is evaluated as code.
//! `saveTypeValues` (an `op`) is the writer call [`write_type_values`] inside the caller's own change; the DOM-free reader
//! [`TypeValueReader`] stands for `typeValueReader(w)`.

use crate::api::R;
use crate::draw::writer::{W, row};
use crate::formula::tables_formula::{FORMULA_LIMITS_EXPR, FORMULA_LIMITS_LABEL, with_formulas};
use crate::wapi::P;
use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J, json};
use std::collections::HashMap;

pub const TYPE_VALUES_PSET: &str = "CadCraft_TypeValues";
pub const TYPE_VALUES_FORMAT: &str = "cadcraft-typevalues";
pub const MAX_VALUES: usize = 8;
pub const MAX_VALUE_TYPES: usize = 500;
const UNITS: [&str; 5] = ["mm", "cm", "m", "in", "ft"];
/// names the formula language or the schedules already use
const RESERVED: [&str; 19] = [
    "width",
    "height",
    "sill",
    "length",
    "thickness",
    "type",
    "mark",
    "level",
    "wall",
    "count",
    "tag",
    "mm",
    "cm",
    "m",
    "inch",
    "ft",
    "true",
    "false",
    "loadbearing",
];

/// `VALUE_FIELDS[kind]`: the sizes a formula of this kind can name (None = not a kind of type that has values)
pub fn value_fields(kind: &str) -> Option<[&'static str; 3]> {
    match kind {
        "door" | "window" => Some(["width", "height", "sill"]),
        "wall" => Some(["length", "height", "thickness"]),
        _ => None,
    }
}
/// `SAMPLE[kind]`: the sizes a check works with (mm)
fn sample(kind: &str) -> Vec<(&'static str, f64)> {
    match kind {
        "door" => vec![("width", 900.0), ("height", 2100.0), ("sill", 0.0)],
        "window" => vec![("width", 1200.0), ("height", 1200.0), ("sill", 900.0)],
        _ => vec![("length", 4000.0), ("height", 2700.0), ("thickness", 200.0)],
    }
}

/// One named formula of a type.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeValue {
    pub name: String,
    pub expr: String,
    pub unit: String,
}
impl TypeValue {
    pub fn to_json(&self) -> J {
        json!({"name": self.name, "expr": self.expr, "unit": self.unit})
    }
}
/// `Map 'kind:key' → [value…]`, in insertion order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypeValues(pub Vec<(String, Vec<TypeValue>)>);
impl TypeValues {
    pub fn get(&self, id: &str) -> Option<&Vec<TypeValue>> {
        self.0.iter().find(|(k, _)| k == id).map(|(_, v)| v)
    }
    pub fn set(&mut self, id: &str, values: Vec<TypeValue>) {
        match self.0.iter_mut().find(|(k, _)| k == id) {
            Some(slot) => slot.1 = values,
            None => self.0.push((id.to_string(), values)),
        }
    }
    pub fn delete(&mut self, id: &str) {
        self.0.retain(|(k, _)| k != id);
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
/// `tidy(s, max)`: control characters as spaces, runs of white space as one, trimmed, at most `max` UTF-16 units
pub fn tidy(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        let c = if c <= '\u{1f}' || c == '\u{7f}' { ' ' } else { c };
        if js_space(c) {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    crate::js::slice16(&out, max)
}
fn tidy_of(v: Option<&J>, max: usize) -> String {
    tidy(&crate::jsv::sval(v), max)
}
/// `sameValueName(a, b)`
pub fn same_value_name(a: &str, b: &str) -> bool {
    tidy(a, 200).to_lowercase() == tidy(b, 200).to_lowercase()
}
/// `typeValueId(kind, key)`
pub fn type_value_id(kind: &str, key: &str) -> String {
    format!("{kind}:{key}")
}

/// A refusal of a name or a formula: its code and what the sentence names.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub code: String,
    pub name: Option<String>,
    pub label: Option<String>,
    pub max: Option<usize>,
}
impl Problem {
    fn of(code: &str) -> Problem {
        Problem { code: code.into(), name: None, label: None, max: None }
    }
}
/// `valueNameProblem(name)`: None when the name can be used
pub fn value_name_problem(name: &str) -> Option<Problem> {
    let n = tidy(name, 200);
    if n.is_empty() {
        return Some(Problem::of("noname"));
    }
    if crate::js::len16(&n) > FORMULA_LIMITS_LABEL || n.chars().any(|c| matches!(c, '[' | ']' | '.' | '"' | '{' | '}')) {
        return Some(Problem::of("badname"));
    }
    let squeezed: String = {
        // n.toLowerCase().replace(/[\s_-]+/g, '')
        n.to_lowercase().chars().filter(|c| !(js_space(*c) || *c == '_' || *c == '-')).collect()
    };
    if RESERVED.contains(&squeezed.as_str()) {
        return Some(Problem { name: Some(n), ..Problem::of("reserved") });
    }
    None
}
fn clean_values(raw: Option<&J>) -> Vec<TypeValue> {
    let mut out: Vec<TypeValue> = Vec::new();
    for v in raw.and_then(J::as_array).map(Vec::as_slice).unwrap_or_default() {
        if out.len() >= MAX_VALUES {
            break;
        }
        let name = tidy_of(v.get("name"), 200);
        let expr = tidy_of(v.get("expr"), FORMULA_LIMITS_EXPR + 1);
        if value_name_problem(&name).is_some()
            || expr.is_empty()
            || crate::js::len16(&expr) > FORMULA_LIMITS_EXPR
            || out.iter().any(|x| same_value_name(&x.name, &name))
        {
            continue;
        }
        let unit = match v.get("unit").and_then(J::as_str) {
            Some(u) if UNITS.contains(&u) => u.to_string(),
            _ => "m".to_string(),
        };
        out.push(TypeValue { name, expr, unit });
    }
    out
}
/// `cleanTypeValues(raw)`: untrusted input (text or the parsed object); never fails
pub fn clean_type_values(raw: Option<&J>) -> TypeValues {
    let parsed;
    let j = match raw {
        Some(J::String(s)) => {
            parsed = crate::jsv::parse(s);
            parsed.as_ref()
        }
        other => other,
    };
    let list: &[J] = match j {
        Some(J::Array(a)) => a,
        Some(o) => o.get("types").and_then(J::as_array).map(Vec::as_slice).unwrap_or_default(),
        None => &[],
    };
    let mut map = TypeValues::default();
    for t in list {
        if map.len() >= MAX_VALUE_TYPES {
            break;
        }
        let kind = t.get("kind").and_then(J::as_str).unwrap_or("");
        let key = tidy_of(t.get("key"), 120);
        if value_fields(kind).is_none() || key.is_empty() {
            continue;
        }
        let values = clean_values(t.get("values"));
        if !values.is_empty() {
            map.set(&type_value_id(kind, &key), values);
        }
    }
    map
}
/// `listTypeValues(map)` → [{ kind, key, values }]
pub fn list_type_values(map: &TypeValues) -> Vec<J> {
    map.0
        .iter()
        .map(|(id, values)| {
            let at = id.find(':').unwrap_or(id.len());
            let key = id.get(at + 1..).unwrap_or("");
            json!({"kind": &id[..at], "key": key, "values": values.iter().map(TypeValue::to_json).collect::<Vec<_>>()})
        })
        .collect()
}
fn project(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}
/// `readTypeValues(w)`
pub fn read_type_values(w: &mut W<'_>) -> TypeValues {
    let Some(pj) = project(w) else { return TypeValues::default() };
    match w.read_pset(pj, TYPE_VALUES_PSET) {
        Ok(Some(ps)) => match ps.get("Values") {
            Some(P::Str(t)) => clean_type_values(Some(&J::String(t.lossy().into_owned()))),
            _ => clean_type_values(None),
        },
        _ => TypeValues::default(),
    }
}
/// `writeTypeValues(w, map)` (inside a change) → the project's id
pub fn write_type_values(w: &mut W<'_>, map: &TypeValues) -> R<Option<Id>> {
    let Some(pj) = project(w) else { return Err(crate::api::JsErr("TypeError".into())) };
    let text = crate::jsv::stringify(&json!({"format": TYPE_VALUES_FORMAT, "version": 1, "types": list_type_values(map)}));
    w.upsert_pset(pj, TYPE_VALUES_PSET, &[row("Values", "IFCTEXT", P::s(&text))])?;
    Ok(Some(pj))
}
/// The body of `saveTypeValues(kind, key, values)`: one type's list set (an empty one removes it) → the project's id
pub fn save_type_values_in(w: &mut W<'_>, kind: &str, key: &str, values: &J) -> R<Option<Id>> {
    let mut map = read_type_values(w);
    let clean = clean_values(Some(values));
    let id = type_value_id(kind, key);
    if clean.is_empty() {
        map.delete(&id);
    } else {
        map.set(&id, clean);
    }
    write_type_values(w, &map)
}

// ---- working out
/// One formula worked out for one element (`workOut`'s entries).
#[derive(Clone, Debug, PartialEq)]
pub struct Calc {
    pub name: String,
    pub expr: String,
    pub unit: String,
    pub kind: String,
    pub ty: Option<J>,
    pub n: Option<f64>,
    pub text: String,
    pub bad: bool,
    pub error: Option<J>,
}
impl Calc {
    pub fn to_json(&self) -> J {
        let mut o = json!({"name": self.name, "expr": self.expr, "unit": self.unit, "kind": self.kind, "type": self.ty,
            "n": self.n, "text": self.text, "bad": self.bad});
        if let (Some(e), Some(m)) = (&self.error, o.as_object_mut()) {
            m.insert("error".into(), e.clone());
        }
        o
    }
}
/// `workOut(kind, values, dims, { fmt, words })`: every value of a type for one element's sizes (mm); `words` as the formula engine takes them
pub fn work_out(kind: &str, values: &[TypeValue], dims: &[(&str, f64)], words: Option<&J>) -> Vec<Calc> {
    let Some(names) = value_fields(kind) else { return Vec::new() };
    if values.is_empty() {
        return Vec::new();
    }
    let nums: Vec<Option<f64>> =
        names.iter().map(|n| dims.iter().find(|(k, _)| k == n).map(|(_, v)| *v).filter(|v| v.is_finite())).collect();
    let table = json!({
        "title": "", "head": names, "cols": names.iter().map(|id| json!({"id": id, "kind": "length"})).collect::<Vec<_>>(),
        "ids": [[0]], "rows": [nums.iter().map(|v| v.map_or(String::new(), crate::js::num_str)).collect::<Vec<_>>()],
        "vals": [nums], "total": null
    });
    let formulas: Vec<J> =
        values.iter().enumerate().map(|(i, v)| json!({"id": format!("v{i}"), "label": v.name, "expr": v.expr, "unit": v.unit})).collect();
    let Ok(r) = with_formulas(&table, &J::Array(formulas), &|_, _| None, words) else { return Vec::new() };
    let n0 = names.len();
    let t = &r["table"];
    let errors = r["errors"].as_array().cloned().unwrap_or_default();
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let col = &t["cols"][n0 + i];
            let err = errors.iter().find(|e| e["label"].as_str() == Some(v.name.as_str()));
            let n = t["vals"][0][n0 + i].as_f64();
            Calc {
                name: v.name.clone(),
                expr: v.expr.clone(),
                unit: v.unit.clone(),
                kind: col["kind"].as_str().unwrap_or("").to_string(),
                ty: col.get("type").filter(|x| !x.is_null() && x.as_bool() != Some(false)).cloned(),
                n,
                text: t["rows"][0][n0 + i].as_str().unwrap_or("").to_string(),
                bad: crate::jsv::truthy(col.get("bad")),
                error: err.map(|e| e["error"].clone()),
            }
        })
        .collect()
}
/// `firstProblem(kind, values)`: the first formula that cannot be used, with its reason (the formula engine's error plus `label`)
fn first_problem(kind: &str, values: &[TypeValue]) -> Option<J> {
    let r = work_out(kind, values, &sample(kind), None).into_iter().find(|x| x.error.is_some())?;
    let mut e = r.error?;
    if let Some(m) = e.as_object_mut() {
        m.insert("label".into(), J::from(r.name));
    }
    Some(e)
}
/// `valuesProblem(kind, values)`: None when every formula can be used on an element of this kind (the pack check)
pub fn values_problem(kind: &str, values: &[TypeValue]) -> Option<J> {
    first_problem(kind, values)
}
/// The result of `withValue` / `withoutValue`: the new list or the refusal.
pub type Edited = Result<Vec<TypeValue>, J>;
fn problem_json(p: &Problem, label: &str) -> J {
    let mut o = Map::new();
    o.insert("code".into(), J::from(p.code.clone()));
    if let Some(n) = &p.name {
        o.insert("name".into(), J::from(n.clone()));
    }
    o.insert("label".into(), J::from(label));
    J::Object(o)
}
/// `withValue(kind, values, value)`: add or change one (by name)
pub fn with_value(kind: &str, values: &[TypeValue], value: &J) -> Edited {
    let name = tidy_of(value.get("name"), 200);
    let expr = tidy_of(value.get("expr"), FORMULA_LIMITS_EXPR + 1);
    if let Some(bad) = value_name_problem(&name) {
        return Err(problem_json(&bad, &name));
    }
    if expr.is_empty() {
        return Err(json!({"code": "empty", "label": name}));
    }
    if crate::js::len16(&expr) > FORMULA_LIMITS_EXPR {
        return Err(json!({"code": "long", "label": name}));
    }
    let mut list: Vec<TypeValue> = values.to_vec();
    let at = list.iter().position(|v| same_value_name(&v.name, &name));
    if at.is_none() && list.len() >= MAX_VALUES {
        return Err(json!({"code": "manyv", "max": MAX_VALUES, "label": name}));
    }
    let unit = match at {
        Some(i) => list.get(i).map(|v| v.unit.clone()).unwrap_or_default(),
        None => match value.get("unit").and_then(J::as_str) {
            Some(u) if UNITS.contains(&u) => u.to_string(),
            _ => "m".to_string(),
        },
    };
    let next = TypeValue { name, expr, unit };
    match at.and_then(|i| list.get_mut(i)) {
        Some(slot) => *slot = next,
        None => list.push(next),
    }
    match first_problem(kind, &list) {
        Some(p) => Err(p),
        None => Ok(list),
    }
}
/// `withoutValue(kind, values, name)`
pub fn without_value(kind: &str, values: &[TypeValue], name: &str) -> Edited {
    let list: Vec<TypeValue> = values.iter().filter(|v| !same_value_name(&v.name, name)).cloned().collect();
    match first_problem(kind, &list) {
        Some(p) => Err(json!({"code": "used", "name": p["label"], "label": name})),
        None => Ok(list),
    }
}
/// `typeValueTypes(map)`: lower-case name → the formula engine's type, for names that mean one thing everywhere
pub fn type_value_types(map: &TypeValues) -> Vec<(String, J)> {
    let mut out: Vec<(String, J)> = Vec::new();
    let mut mixed: Vec<String> = Vec::new();
    for (id, values) in &map.0 {
        let kind = &id[..id.find(':').unwrap_or(id.len())];
        for r in work_out(kind, values, &sample(kind), None) {
            let Some(ty) = r.ty.as_ref().filter(|t| !r.bad && t["k"].as_str() == Some("num")) else { continue };
            let key = r.name.to_lowercase();
            match out.iter().find(|(k, _)| *k == key) {
                Some((_, had)) if had["p"] != ty["p"] => mixed.push(key),
                Some(_) => {}
                None => out.push((key, ty.clone())),
            }
        }
    }
    out.retain(|(k, _)| !mixed.contains(k));
    out
}

/// What `typeValueReader(w)(id, name)` gives: the value (a number, or its words) and the calc.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeValueRead {
    pub number: Option<f64>,
    pub text: String,
    pub name: String,
    pub calc: Calc,
}
/// `typeValueReader(w, { words })`: (id, name) → the value of that name the element's type keeps, worked out for this element
pub struct TypeValueReader {
    map: TypeValues,
    words: Option<J>,
    elements: Option<HashMap<u64, (String, String, Vec<(&'static str, f64)>)>>,
    cache: HashMap<u64, Vec<Calc>>,
}
impl TypeValueReader {
    pub fn new(w: &mut W<'_>, words: Option<J>) -> TypeValueReader {
        TypeValueReader { map: read_type_values(w), words, elements: None, cache: HashMap::new() }
    }
    fn load(&mut self, w: &mut W<'_>) -> R<()> {
        let mut el = HashMap::new();
        let walls = crate::draw::wall_model::read_model_walls(w, None)?;
        for x in &walls {
            el.insert(
                id_key(x.base.id),
                (
                    "wall".to_string(),
                    x.base.type_key.clone(),
                    vec![("length", x.base.len), ("height", x.base.height), ("thickness", x.base.t)],
                ),
            );
        }
        for o in crate::draw::openings17::read_openings(w, None, &walls)? {
            let key = if o.family.is_empty() { o.type_key.clone() } else { o.family.clone() };
            el.insert(id_key(o.id), (o.kind().to_string(), key, vec![("width", o.width), ("height", o.height), ("sill", o.sill)]));
        }
        self.elements = Some(el);
        Ok(())
    }
    /// `read(id, name)`: None when the element has no value of this name
    pub fn read(&mut self, w: &mut W<'_>, id: Id, name: &str) -> R<Option<TypeValueRead>> {
        if self.map.is_empty() {
            return Ok(None);
        }
        if self.elements.is_none() {
            self.load(w)?;
        }
        let Some((kind, key, dims)) = self.elements.as_ref().and_then(|e| e.get(&id_key(id))).cloned() else { return Ok(None) };
        let Some(values) = self.map.get(&type_value_id(&kind, &key)) else { return Ok(None) };
        if !values.iter().any(|v| same_value_name(&v.name, name)) {
            return Ok(None);
        }
        if !self.cache.contains_key(&id_key(id)) {
            let d: Vec<(&str, f64)> = dims.iter().map(|(k, v)| (*k, *v)).collect();
            self.cache.insert(id_key(id), work_out(&kind, values, &d, self.words.as_ref()));
        }
        let Some(c) = self.cache.get(&id_key(id)).and_then(|l| l.iter().find(|x| same_value_name(&x.name, name))) else { return Ok(None) };
        Ok(Some(TypeValueRead { number: c.n, text: c.text.clone(), name: c.name.clone(), calc: c.clone() }))
    }
}
