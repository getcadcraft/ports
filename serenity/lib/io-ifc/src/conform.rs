//! conform.js: does an IFC file match its own schema? The check every IFC writer in the suite is tested with. Reads the
//! file and compares each line with the schema table of the schema the file names:
//! the class exists in that schema and is not abstract; the number of attributes is exactly the schema's (derived ones
//! written `*` or `$`); a required attribute is not unset; an enumeration value is one the schema lists; an integer
//! attribute holds an integer; every `#reference` points at a line that exists.

use std::collections::HashMap;

use crate::model::{Id, IfcFile};
use crate::schema::Attr;
use crate::step::StepError;
use crate::value::Value;
use crate::write::js_num;

/// One finding.
#[derive(Clone, Debug, PartialEq)]
pub struct ConformError {
    pub id: Id,
    pub cls: String,
    pub code: &'static str,
    pub text: String,
}

/// The result of [`conform`].
#[derive(Clone, Debug)]
pub struct Conformance {
    pub schema: &'static str,
    pub lines: usize,
    pub ok: bool,
    /// the first `max` findings
    pub errors: Vec<ConformError>,
    /// findings per code, in the order the codes first came up
    pub counts: Vec<(&'static str, usize)>,
}

/// The default of `conform`'s `max`.
pub const MAX_ERRORS: usize = 200;

struct Acc {
    max: usize,
    errors: Vec<ConformError>,
    counts: Vec<(&'static str, usize)>,
}

impl Acc {
    fn err(&mut self, id: Id, cls: &str, code: &'static str, text: String) {
        match self.counts.iter_mut().find(|(c, _)| *c == code) {
            Some(c) => c.1 = c.1.saturating_add(1),
            None => self.counts.push((code, 1)),
        }
        if self.errors.len() < self.max {
            self.errors.push(ConformError { id, cls: cls.to_string(), code, text });
        }
    }
}

fn walk(m: &IfcFile<'_>, acc: &mut Acc, enums: &mut HashMap<String, Option<Vec<String>>>, id: Id, cls: &str, v: &Value, at: &Attr) {
    match v {
        Value::List(l) => {
            for x in l.iter() {
                walk(m, acc, enums, id, cls, x, at);
            }
        }
        Value::Ref(r) => {
            if !m.has(*r) {
                acc.err(id, cls, "ref", format!("{cls}.{} points at #{}, which is not in the file", at.name, js_num(*r)));
            }
        }
        Value::Enum(e) => {
            if !e.is_empty()
                && &*at.t.base == "e"
                && let Some(tn) = at.t.tname.as_deref()
            {
                let set = enums.entry(tn.to_string()).or_insert_with(|| {
                    if m.schema.type_code(tn) == Some("e") {
                        m.schema.type_members(tn).map(|s| s.split(';').map(str::to_string).collect())
                    } else {
                        None
                    }
                });
                if let Some(ok) = set
                    && !ok.iter().any(|x| x == &**e)
                {
                    acc.err(id, cls, "enum", format!("{cls}.{} .{e}. is not a value of {tn}", at.name));
                }
            }
        }
        Value::Num(n) if &*at.t.base == "i" && (n.fract() != 0.0 || !n.is_finite()) => {
            acc.err(id, cls, "integer", format!("{cls}.{} {} is not an integer", at.name, crate::upgrade::js_num_any(*n)));
        }
        _ => {}
    }
}

/// `conform(file, { max })`: a file that is not a schema match comes back with its findings (the first `max`).
pub fn conform(m: &IfcFile<'_>, max: usize) -> Result<Conformance, StepError> {
    let s = m.schema;
    let mut acc = Acc { max, errors: Vec::new(), counts: Vec::new() };
    let mut lines = 0usize;
    let mut enums: HashMap<String, Option<Vec<String>>> = HashMap::new();
    for id in m.ids() {
        let up = match m.ty(id) {
            None | Some("") => continue, // a complex instance
            Some(t) => t.to_string(),
        };
        lines = lines.saturating_add(1);
        let Some(e) = s.entity(&up) else {
            acc.err(id, &up, "class", format!("{up} is not a class of {}", m.schema_name));
            continue;
        };
        if e.is_abstract {
            acc.err(id, &e.name, "abstract", format!("{} is abstract", e.name));
            continue;
        }
        let Some(p) = m.params(id)? else { continue };
        if p.len() != e.attrs.len() {
            acc.err(id, &e.name, "count", format!("{} has {} attributes, the schema has {}", e.name, p.len(), e.attrs.len()));
            continue;
        }
        for (at, v) in e.attrs.iter().zip(p.iter()) {
            if matches!(v, Value::Null) && !at.t.opt && !e.derived.contains(&at.name) {
                acc.err(id, &e.name, "required", format!("{}.{} is required", e.name, at.name));
                continue;
            }
            if !matches!(v, Value::Null) {
                walk(m, &mut acc, &mut enums, id, &e.name, v, at);
            }
        }
    }
    Ok(Conformance { schema: m.schema_name, lines, ok: acc.errors.is_empty(), errors: acc.errors, counts: acc.counts })
}
