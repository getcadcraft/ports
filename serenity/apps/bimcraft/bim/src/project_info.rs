//! project-info.js (BimCraft 0.17.0, MW.83): project information with fields and groups of your own. No DOM.
//! This file holds what stands apart from the open model: the ready groups, the checking of a value by its kind, `clean_info` (the form,
//! a file or a CSV hands the information over: untrusted), the codes the project has adopted, keys, the printed text of a value and the
//! CSV form. The information is held as `serde_json::Value` (`{ groups: [{ id, name, foreign?, fields: [{ key, name, kind, value }] }],
//! codes? }`), read the way the JavaScript reads it.
//!
//! Words come from the caller's `t(key, english)`; a CSV's yes/no and the error keys are the JavaScript's.
//! The part that reads and writes the IfcProject (`readProjectInfo`, `saveInfoOp`, `clearValuesOp`) is in `project_info_model.rs`.

use serde_json::{Map, Value as J};

use crate::carbon_factors::norm;
use crate::js::{self, str_num};
use crate::jsv::{self, jstr, sstr, sval};

pub const INDEX_PSET: &str = "CadCraft_ProjectInfo";
pub const INDEX_FORMAT: &str = "cadcraft-projectinfo 1";
/// The code editions the project has adopted live in a set of their own.
pub const CODES_PSET: &str = "CadCraft_CodesAdopted";
pub const CODE_LIMITS_ROWS: usize = 100;
pub const CODE_LIMITS_NAME: usize = 120;
pub const CODE_LIMITS_EDITION: usize = 40;
pub const CODE_LIMITS_NOTE: usize = 300;
pub const KINDS: [&str; 6] = ["text", "longtext", "date", "number", "yesno", "link"];
pub const LIMIT_GROUPS: usize = 40;
pub const LIMIT_FIELDS: usize = 500;
pub const LIMIT_NAME: usize = 60;
pub const LIMIT_TEXT: usize = 300;
pub const LIMIT_LONGTEXT: usize = 4000;
pub const LIMIT_LINK: usize = 500;
pub const LIMIT_CSV: usize = 400_000;
/// `[id, English, IFC attribute]` of the three fields that ARE the IfcProject's attributes.
pub const PROJECT_FIELDS: [(&str, &str, &str); 3] =
    [("name", "Name", "Name"), ("longname", "Long name", "LongName"), ("phase", "Phase", "Phase")];

/// `IFC_TYPE[kind]`: the IFC value type a kind is written as.
pub fn ifc_type(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "text" | "date" | "link" => "IFCLABEL",
        "longtext" => "IFCTEXT",
        "number" => "IFCREAL",
        "yesno" => "IFCBOOLEAN",
        _ => return None,
    })
}

/// `{ key, fill }`: the key of a word and what goes into it.
#[derive(Clone, Debug, PartialEq)]
pub struct InfoErr {
    pub key: String,
    pub fill: Map<String, J>,
}

impl InfoErr {
    pub fn to_json(&self) -> J {
        jsv::jobj(vec![("key", jstr(&self.key)), ("fill", J::Object(self.fill.clone()))])
    }
}

/// `err(key, fill)`.
pub fn err(key: &str, fill: &[(&str, J)]) -> InfoErr {
    let mut m = Map::new();
    for (k, v) in fill {
        m.insert((*k).to_string(), v.clone());
    }
    InfoErr { key: key.to_string(), fill: m }
}

fn errs_json(e: &[InfoErr]) -> J {
    J::Array(e.iter().map(InfoErr::to_json).collect())
}

/// `oneLine(s, max)` for a JSON value (`String(s ?? '')`).
fn one_line_v(v: Option<&J>, max: usize) -> String {
    jsv::one_line(&sval(v), max)
}

/// `slug(s)`: letters and digits of a-z only (accents folded), lower case, 24 at most.
pub fn slug(v: Option<&J>) -> String {
    let n: String = norm(&sval(v)).chars().filter(|c| *c != ' ').collect();
    js::slice16(&n, 24)
}

/// `isDate(s)`: `YYYY-MM-DD` that is a real day.
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b.get(r).is_some_and(|x| x.iter().all(u8::is_ascii_digit));
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let part = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    let (y, m, d) = (part(0..4), part(5..7), part(8..10));
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    d >= 1 && d <= dim
}

/// `t(key, english)` as the page gives it; `default_t` keeps the English.
pub fn default_t(_k: &str, en: &str) -> String {
    en.to_string()
}

fn field_j(key: &str, name: &str, kind: &str, value: J) -> J {
    jsv::jobj(vec![("key", jstr(key)), ("name", jstr(name)), ("kind", jstr(kind)), ("value", value)])
}

/// `readyGroups(t)`: the five ready groups, empty.
pub fn ready_groups(t: &dyn Fn(&str, &str) -> String) -> J {
    let f = |key: &str, en: &str, kind: &str| field_j(key, &t(&format!("pi.f.{key}"), en), kind, J::Null);
    let g = |id: &str, en: &str, fields: Vec<J>| {
        jsv::jobj(vec![("id", jstr(id)), ("name", jstr(&t(&format!("pi.g.{id}"), en))), ("fields", J::Array(fields))])
    };
    J::Array(vec![
        g(
            "project",
            "Project",
            vec![
                f("project.name", "Name", "text"),
                f("project.longname", "Long name", "text"),
                f("project.phase", "Phase", "text"),
                f("project.number", "Project number", "text"),
                f("project.description", "Description", "longtext"),
            ],
        ),
        g(
            "site",
            "Site",
            vec![f("site.address", "Address", "longtext"), f("site.plot", "Plot number", "text"), f("site.zoning", "Zoning", "text")],
        ),
        g(
            "client",
            "Client",
            vec![
                f("client.name", "Name", "text"),
                f("client.address", "Address", "longtext"),
                f("client.phone", "Phone", "text"),
                f("client.email", "Email", "link"),
            ],
        ),
        g(
            "designteam",
            "Design team",
            vec![
                f("designteam.architect", "Architect", "text"),
                f("designteam.structure", "Structural engineer", "text"),
                f("designteam.services", "Services engineer", "text"),
                f("designteam.drawnby", "Drawn by", "text"),
            ],
        ),
        g(
            "approvals",
            "Approvals",
            vec![
                f("approvals.authority", "Authority", "text"),
                f("approvals.reference", "Reference", "text"),
                f("approvals.submitted", "Date submitted", "date"),
                f("approvals.granted", "Date granted", "date"),
            ],
        ),
    ])
}

/// `CTRL`: the control characters but tab, line feed and carriage return.
fn is_ctrl(c: char) -> bool {
    let u = c as u32;
    matches!(u, 0..=8 | 0x0b | 0x0c | 0x0e..=0x1f | 0x7f)
}

/// `checkInfoValue(kind, value)`: a value as its kind keeps it (`Ok(Null)` = no value), or the error.
pub fn check_info_value(kind: &str, value: Option<&J>) -> Result<J, InfoErr> {
    if matches!(value, None | Some(J::Null)) {
        return Ok(J::Null);
    }
    let v = value;
    if kind == "yesno" {
        if let Some(J::String(s)) = v {
            if js::trim(s).is_empty() {
                return Ok(J::Null);
            }
        }
        let s = js::lower(js::trim(&sval(v)));
        if v == Some(&J::Bool(true)) || ["1", "yes", "true", "y", "si", "sí"].contains(&s.as_str()) {
            return Ok(J::Bool(true));
        }
        if v == Some(&J::Bool(false)) || ["0", "no", "false", "n"].contains(&s.as_str()) {
            return Ok(J::Bool(false));
        }
        return Err(err("pi.err.yesno", &[]));
    }
    if kind == "number" {
        if let Some(J::String(s)) = v {
            if js::trim(s).is_empty() {
                return Ok(J::Null);
            }
        }
        let n = match v {
            Some(J::Number(x)) => x.as_f64().unwrap_or(f64::NAN),
            _ => str_num(&js::trim(&sval(v)).replacen(',', ".", 1)),
        };
        return if n.is_finite() { Ok(jsv::jnum(n)) } else { Err(err("pi.err.number", &[("value", jstr(&js::slice16(&sval(v), 40)))])) };
    }
    if kind == "longtext" {
        let raw = sval(v).replace("\r\n", "\n").replace('\r', "\n");
        let cleaned: String = raw.chars().map(|c| if is_ctrl(c) { ' ' } else { c }).collect();
        let s = js::trim(&js::slice16(&cleaned, LIMIT_LONGTEXT)).to_string();
        return Ok(if s.is_empty() { J::Null } else { jstr(&s) });
    }
    let s = one_line_v(v, if kind == "link" { LIMIT_LINK } else { LIMIT_TEXT });
    if s.is_empty() {
        return Ok(J::Null);
    }
    if kind == "date" {
        return if is_date(&s) { Ok(jstr(&s)) } else { Err(err("pi.err.date", &[("value", jstr(&js::slice16(&s, 40)))])) };
    }
    if kind == "link" {
        let head = js::trim_start(&s);
        let lower = head.to_ascii_lowercase();
        if ["javascript:", "data:", "vbscript:"].iter().any(|p| lower.starts_with(p)) {
            return Err(err("pi.err.link", &[("value", jstr(&js::slice16(&s, 40)))]));
        }
    }
    Ok(jstr(&s))
}

/// `cleanCodes(raw, errors)`: untrusted code rows to clean rows; a row with nothing in it is dropped, a date that is not one is emptied and said.
pub fn clean_codes(raw: Option<&J>, errors: &mut Vec<InfoErr>) -> Vec<J> {
    let mut out = Vec::new();
    let Some(J::Array(rows)) = raw else {
        return out;
    };
    for r in rows.iter().take(CODE_LIMITS_ROWS) {
        if !matches!(r, J::Object(_)) {
            continue;
        }
        let name = one_line_v(jsv::get(r, "name"), CODE_LIMITS_NAME);
        let edition = one_line_v(jsv::get(r, "edition"), CODE_LIMITS_EDITION);
        let mut adopted = one_line_v(jsv::get(r, "adopted"), 40);
        let note = one_line_v(jsv::get(r, "note"), CODE_LIMITS_NOTE);
        if !adopted.is_empty() && !is_date(&adopted) {
            errors.push(err("pi.err.date", &[("value", jstr(&adopted)), ("name", jstr(&name))]));
            adopted = String::new();
        }
        if !(name.is_empty() && edition.is_empty() && adopted.is_empty() && note.is_empty()) {
            out.push(jsv::jobj(vec![
                ("name", jstr(&name)),
                ("edition", jstr(&edition)),
                ("adopted", jstr(&adopted)),
                ("note", jstr(&note)),
            ]));
        }
    }
    out
}

/// `codesText(codes)`: "name edition; name edition", what a title block or a heading prints.
pub fn codes_text(codes: Option<&J>) -> String {
    let Some(J::Array(rows)) = codes else {
        return String::new();
    };
    rows.iter()
        .map(|c| {
            let parts: Vec<String> =
                [jsv::get(c, "name"), jsv::get(c, "edition")].iter().filter(|x| jsv::truthy(**x)).map(|x| sval(*x)).collect();
            parts.join(" ")
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

fn groups_of(info: &J) -> &[J] {
    match jsv::get(info, "groups") {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
fn fields_of(g: &J) -> &[J] {
    match jsv::get(g, "fields") {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}

/// `newGroupId(info, name)`: a group id not yet used.
pub fn new_group_id(info: &J, name: &str) -> String {
    let used: Vec<String> = groups_of(info).iter().map(|g| sval(jsv::get(g, "id"))).collect();
    let s = slug(Some(&jstr(name)));
    let base = if s.is_empty() { "group".to_string() } else { s };
    let mut id = base.clone();
    let mut n: u64 = 2;
    while used.contains(&id) {
        id = format!("{base}{n}");
        n = n.saturating_add(1);
    }
    id
}

/// `newKey(info, groupId, name)`: a key for a new field.
pub fn new_key(info: &J, group_id: &str, name: &str) -> String {
    let used: Vec<String> = groups_of(info).iter().flat_map(|g| fields_of(g).iter().map(|f| sval(jsv::get(f, "key")))).collect();
    let s = slug(Some(&jstr(name)));
    let base = format!("{group_id}.{}", if s.is_empty() { "field" } else { &s });
    let mut k = base.clone();
    let mut n: u64 = 2;
    while used.contains(&k) {
        k = format!("{base}{n}");
        n = n.saturating_add(1);
    }
    k
}

fn key_ok(key: &str) -> bool {
    let Some((a, b)) = key.split_once('.') else {
        return false;
    };
    let part = |p: &str| (1..=24).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    part(a) && part(b)
}

fn or_default(s: String, d: &str) -> String {
    if s.is_empty() { d.to_string() } else { s }
}

/// `cleanInfo(raw, { t })`: information as the form, a file or a CSV hands it over (untrusted): limits kept, names cleaned, ids and keys made
/// stable and unique, values checked by kind (a value that does not fit is dropped and said). The Project group keeps its three attribute fields.
pub fn clean_info(raw: &J, t: &dyn Fn(&str, &str) -> String) -> (J, Vec<InfoErr>) {
    let mut errors: Vec<InfoErr> = Vec::new();
    let parsed;
    let obj: &J = if let J::String(s) = raw {
        match jsv::parse(s) {
            Some(v) => {
                parsed = v;
                &parsed
            }
            None => return (jsv::jobj(vec![("groups", J::Array(vec![]))]), vec![err("pi.err.json", &[])]),
        }
    } else {
        raw
    };
    let list: Option<&[J]> = match obj {
        J::Array(a) => Some(a),
        J::Object(_) => match jsv::get(obj, "groups") {
            Some(J::Array(a)) => Some(a),
            _ => None,
        },
        _ => None,
    };
    let Some(list) = list else {
        let quiet = matches!(raw, J::Null) || raw == &jstr("");
        return (jsv::jobj(vec![("groups", J::Array(vec![]))]), if quiet { vec![] } else { vec![err("pi.err.json", &[])] });
    };
    let mut groups: Vec<Map<String, J>> = Vec::new();
    let mut gids: Vec<String> = Vec::new();
    let mut gnames: Vec<String> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let mut n_fields = 0usize;
    for g in list.iter().take(LIMIT_GROUPS) {
        if !matches!(g, J::Object(_) | J::Array(_)) {
            errors.push(err("pi.err.row", &[]));
            continue;
        }
        let name = one_line_v(jsv::get(g, "name"), LIMIT_NAME);
        if name.is_empty() {
            errors.push(err("pi.err.groupname", &[]));
            continue;
        }
        if gnames.contains(&js::lower(&name)) {
            errors.push(err("pi.err.groupdup", &[("name", jstr(&name))]));
            continue;
        }
        let gid_slug = slug(jsv::get(g, "id"));
        let base_id = if !gid_slug.is_empty() { gid_slug } else { or_default(slug(Some(&jstr(&name))), "group") };
        let mut id = base_id.clone();
        let mut n: u64 = 2;
        while gids.contains(&id) {
            id = format!("{base_id}{n}");
            n = n.saturating_add(1);
        }
        let foreign = jsv::truthy(jsv::get(g, "foreign"));
        let mut fields: Vec<J> = Vec::new();
        let mut fnames: Vec<String> = Vec::new();
        let flist: &[J] = match jsv::get(g, "fields") {
            Some(J::Array(a)) => a,
            _ => &[],
        };
        for f in flist {
            if n_fields >= LIMIT_FIELDS {
                errors.push(err("pi.err.toomanyfields", &[("n", jsv::jnum(LIMIT_FIELDS as f64))]));
                break;
            }
            if !matches!(f, J::Object(_) | J::Array(_)) {
                errors.push(err("pi.err.row", &[]));
                continue;
            }
            let fname = one_line_v(jsv::get(f, "name"), LIMIT_NAME);
            if fname.is_empty() {
                errors.push(err("pi.err.fieldname", &[("group", jstr(&name))]));
                continue;
            }
            if fnames.contains(&js::lower(&fname)) {
                errors.push(err("pi.err.fielddup", &[("name", jstr(&fname)), ("group", jstr(&name))]));
                continue;
            }
            let fk = jsv::get(f, "kind");
            let kind: String = if foreign {
                "text".into()
            } else {
                match fk {
                    Some(J::String(k)) if KINDS.contains(&k.as_str()) => k.clone(),
                    _ => "text".into(),
                }
            };
            if fk.is_some() && fk != Some(&jstr(&kind)) && !foreign {
                errors.push(err("pi.err.kind", &[("name", jstr(&fname)), ("kind", jstr(&js::slice16(&sstr(fk), 20)))]));
            }
            let mut key = sval(jsv::get(f, "key"));
            if !key_ok(&key) || keys.contains(&key) {
                let fs = or_default(slug(Some(&jstr(&fname))), "field");
                key = format!("{id}.{fs}");
                let mut n: u64 = 2;
                while keys.contains(&key) {
                    key = format!("{id}.{fs}{n}");
                    n = n.saturating_add(1);
                }
            }
            let value = match check_info_value(&kind, jsv::get(f, "value")) {
                Ok(v) => v,
                Err(mut e) => {
                    e.fill.insert("name".into(), jstr(&fname));
                    errors.push(e);
                    J::Null
                }
            };
            keys.push(key.clone());
            fnames.push(js::lower(&fname));
            n_fields += 1;
            fields.push(field_j(&key, &fname, &kind, value));
        }
        gids.push(id.clone());
        gnames.push(js::lower(&name));
        let mut gm = Map::new();
        gm.insert("id".into(), jstr(&id));
        gm.insert("name".into(), jstr(&name));
        gm.insert("fields".into(), J::Array(fields));
        if foreign {
            gm.insert("foreign".into(), J::Bool(true));
        }
        groups.push(gm);
    }
    if list.len() > LIMIT_GROUPS {
        errors.push(err("pi.err.toomanygroups", &[("n", jsv::jnum(LIMIT_GROUPS as f64))]));
    }
    // the Project group's attributes are always there, first, in this order, as text
    let at_pg = groups.iter().position(|g| g.get("id") == Some(&jstr("project")) && !g.contains_key("foreign"));
    let at_pg = match at_pg {
        Some(i) => i,
        None => {
            let mut gm = Map::new();
            gm.insert("id".into(), jstr("project"));
            gm.insert("name".into(), jstr(&t("pi.g.project", "Project")));
            gm.insert("fields".into(), J::Array(vec![]));
            groups.insert(0, gm);
            0
        }
    };
    if let Some(J::Array(pf)) = groups.get_mut(at_pg).and_then(|g| g.get_mut("fields")) {
        for (i, (id, en, _)) in PROJECT_FIELDS.iter().enumerate() {
            let key = format!("project.{id}");
            let at = pf.iter().position(|f| jsv::get(f, "key") == Some(&jstr(&key)));
            let f = match at {
                Some(a) => {
                    let mut f = pf.remove(a);
                    if let J::Object(m) = &mut f {
                        m.insert("kind".into(), jstr("text"));
                    }
                    f
                }
                None => field_j(&key, &t(&format!("pi.f.{key}"), en), "text", J::Null),
            };
            pf.insert(i.min(pf.len()), f);
        }
    }
    let mut info = Map::new();
    info.insert("groups".into(), J::Array(groups.into_iter().map(J::Object).collect()));
    if let Some(c @ J::Array(_)) = jsv::get(obj, "codes") {
        let rows = clean_codes(Some(c), &mut errors);
        info.insert("codes".into(), J::Array(rows));
    }
    (J::Object(info), errors)
}

/// `infoValue(info, key)`: the value of a field, or null.
pub fn info_value(info: &J, key: &str) -> J {
    for g in groups_of(info) {
        for f in fields_of(g) {
            if jsv::get(f, "key") == Some(&jstr(key)) {
                return jsv::get(f, "value").cloned().unwrap_or(J::Null);
            }
        }
    }
    J::Null
}

/// `infoText(info, key, words)`: a value as a heading, sheet or document prints it ('' when empty). Yes / No come from `words`.
pub fn info_text(info: &J, key: &str, yes: &str, no: &str) -> String {
    let f = groups_of(info).iter().flat_map(fields_of).find(|x| jsv::get(x, "key") == Some(&jstr(key)));
    let Some(f) = f else {
        return String::new();
    };
    let v = jsv::get(f, "value");
    if matches!(v, None | Some(J::Null)) {
        return String::new();
    }
    if jsv::get(f, "kind") == Some(&jstr("yesno")) {
        return (if jsv::truthy(v) { yes } else { no }).to_string();
    }
    sval(v)
}

/// `infoMap(info, words)`: `{ key: printed text }` for the fields that have a value, what title blocks take (`codes` is the adopted codes).
pub fn info_map(info: &J, yes: &str, no: &str) -> J {
    let mut out = Map::new();
    for g in groups_of(info) {
        for f in fields_of(g) {
            let key = sval(jsv::get(f, "key"));
            let s = info_text(info, &key, yes, no);
            if !s.is_empty() {
                out.insert(key, jstr(&s));
            }
        }
    }
    let codes = codes_text(jsv::get(info, "codes"));
    if !codes.is_empty() {
        out.insert("codes".into(), jstr(&codes));
    }
    J::Object(out)
}

/// `rowOf(f)`: the `[name, IFC type, value]` a field is written as, or None when it has no value.
pub fn row_of(f: &J) -> Option<(String, &'static str, J)> {
    match jsv::get(f, "value") {
        None | Some(J::Null) => None,
        Some(v) => {
            let kind = sval(jsv::get(f, "kind"));
            Some((sval(jsv::get(f, "name")), ifc_type(&kind)?, v.clone()))
        }
    }
}

/// `setNames(groups, foreignNames)`: the set name each group writes, as `(group id, name)` in order: its own name where legal and free, else
/// `CadCraft_Info_<id>`.
pub fn set_names(groups: &[J], foreign_names: &[String]) -> Vec<(String, String)> {
    let mut taken: Vec<String> = foreign_names.iter().map(|n| js::lower(n)).collect();
    let mut out: Vec<(String, String)> = Vec::new();
    for g in groups {
        let mut n = sval(jsv::get(g, "name"));
        let id = sval(jsv::get(g, "id"));
        if !set_name_legal(&n) || n.to_ascii_lowercase().starts_with("cadcraft_") || taken.contains(&js::lower(&n)) {
            n = format!("CadCraft_Info_{id}");
        }
        taken.push(js::lower(&n));
        if let Some(e) = out.iter_mut().find(|x| x.0 == id) {
            e.1 = n;
        } else {
            out.push((id, n));
        }
    }
    out
}

/// `SET_RE`: `^[A-Za-z][A-Za-z0-9 _.-]{0,59}$`.
fn set_name_legal(n: &str) -> bool {
    let b = n.as_bytes();
    b.first().is_some_and(u8::is_ascii_alphabetic)
        && b.len() <= 60
        && n.is_ascii()
        && b.iter().skip(1).all(|c| c.is_ascii_alphanumeric() || matches!(c, b' ' | b'_' | b'.' | b'-'))
}

/// `asBool(v)`.
pub fn as_bool(v: &J) -> bool {
    match v {
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64() == Some(1.0),
        J::String(s) => s == "T" || s == ".T." || js::lower(s) == "true",
        other => js::lower(&sval(Some(other))) == "true",
    }
}

/// `storedValue(kind, v)`: a value read from a property as its kind keeps it.
pub fn stored_value(kind: &str, v: &J) -> J {
    if matches!(v, J::Null) || v == &jstr("") {
        return J::Null;
    }
    if kind == "yesno" {
        return J::Bool(as_bool(v));
    }
    if kind == "number" {
        let n = jsv::num(Some(v));
        return if n.is_finite() { jsv::jnum(n) } else { J::Null };
    }
    match check_info_value(kind, Some(v)) {
        Ok(c) => c,
        Err(_) => jstr(&js::slice16(&sval(Some(v)), LIMIT_TEXT)),
    }
}

// ------------------------------------------------------------------------------------------------ CSV

fn is_formula_start(c: char) -> bool {
    matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r')
}

/// `/^'*[=+\-@\t\r]/`.
fn has_formula_start(s: &str) -> bool {
    s.trim_start_matches('\'').chars().next().is_some_and(is_formula_start)
}

/// `/^-?\d+([.,]\d+)?([eE][+-]?\d+)?$/`.
fn plain_number(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let st = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i > st
    };
    if b.get(i) == Some(&b'-') {
        i += 1;
    }
    if !digits(&mut i) {
        return false;
    }
    if matches!(b.get(i), Some(b'.') | Some(b',')) {
        let save = i;
        i += 1;
        if !digits(&mut i) {
            i = save;
        }
    }
    if matches!(b.get(i), Some(b'e') | Some(b'E')) {
        let save = i;
        i += 1;
        if matches!(b.get(i), Some(b'+') | Some(b'-')) {
            i += 1;
        }
        if !digits(&mut i) {
            i = save;
        }
    }
    i == b.len()
}

/// `q(s)`: one CSV cell; a value that starts like a formula gets a leading `'`.
pub fn csv_cell(s: &str) -> String {
    let g = if has_formula_start(s) && !plain_number(s) { format!("'{s}") } else { s.to_string() };
    let quote = s.chars().any(|c| matches!(c, '"' | ',' | '\n' | '\r' | ';')) || s.chars().next().is_some_and(is_formula_start);
    if quote { format!("\"{}\"", g.replace('"', "\"\"")) } else { g }
}

/// `infoCsv(info)`: group, field, key, kind, value: one row a field.
pub fn info_csv(info: &J) -> String {
    let mut rows: Vec<Vec<String>> = vec![["Group", "Field", "Key", "Kind", "Value"].iter().map(|s| (*s).to_string()).collect()];
    for g in groups_of(info) {
        for f in fields_of(g) {
            let v = jsv::get(f, "value");
            let value = match v {
                None | Some(J::Null) => String::new(),
                Some(x) => {
                    if jsv::get(f, "kind") == Some(&jstr("yesno")) {
                        (if jsv::truthy(Some(x)) { "yes" } else { "no" }).to_string()
                    } else {
                        sval(Some(x))
                    }
                }
            };
            rows.push(vec![
                sval(jsv::get(g, "name")),
                sval(jsv::get(f, "name")),
                sval(jsv::get(f, "key")),
                sval(jsv::get(f, "kind")),
                value,
            ]);
        }
    }
    let mut out = rows.iter().map(|r| r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n");
    out.push_str("\r\n");
    out
}

/// `parseCsv(text)`: rows of cells; quotes, doubled quotes, CR LF.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut inq = false;
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let s: Vec<char> = t.chars().collect();
    let mut i = 0;
    while let Some(&c) = s.get(i) {
        if inq {
            if c == '"' {
                if s.get(i + 1) == Some(&'"') {
                    cur.push('"');
                    i += 1;
                } else {
                    inq = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            inq = true;
        } else if c == ',' {
            row.push(std::mem::take(&mut cur));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && s.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cur));
            if row.len() > 1 || row.first().is_some_and(|x| !x.is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            cur.push(c);
        }
        i += 1;
    }
    if !cur.is_empty() || !row.is_empty() {
        row.push(cur);
        rows.push(row);
    }
    rows
}

/// `x.replace(/^'(?='*[=+\-@\t\r])/, '')`: without the `'` `info_csv` puts before a formula character.
fn unquote_formula(x: &str) -> String {
    match x.strip_prefix('\'') {
        Some(rest) if has_formula_start(rest) => rest.to_string(),
        _ => x.to_string(),
    }
}

/// `readInfoCsv(text, info)`: values from CSV text into a copy of `info`, matched by key (then by group and field name).
/// Returns `(info, changed, errors)`.
pub fn read_info_csv(text: &str, info: &J) -> (J, usize, Vec<InfoErr>) {
    let mut errors: Vec<InfoErr> = Vec::new();
    let mut out = info.clone();
    if js::len16(text) > LIMIT_CSV {
        return (out, 0, vec![err("pi.err.csvbig", &[])]);
    }
    let rows = parse_csv(text);
    if rows.first().is_none_or(|r| r.len() < 5) {
        return (out, 0, vec![err("pi.err.csvhead", &[])]);
    }
    let mut changed = 0usize;
    let cell = |r: &[String], i: usize| r.get(i).map(|x| unquote_formula(x));
    for r in rows.iter().skip(1).take(LIMIT_FIELDS * 2 - 1) {
        let gname = cell(r, 0);
        let fname = cell(r, 1);
        let key = cell(r, 2);
        let value = cell(r, 4).unwrap_or_default();
        let gtxt = gname.clone().unwrap_or_else(|| "undefined".into());
        let ftxt = fname.clone().unwrap_or_else(|| "undefined".into());
        // find the field: by key, else by group and field name
        let mut at: Option<(usize, usize)> = None;
        if let Some(k) = &key {
            'a: for (gi, g) in groups_of(&out).iter().enumerate() {
                for (fi, f) in fields_of(g).iter().enumerate() {
                    if jsv::get(f, "key") == Some(&jstr(k)) {
                        at = Some((gi, fi));
                        break 'a;
                    }
                }
            }
        }
        if at.is_none() {
            let gl = js::lower(&gtxt);
            let fl = js::lower(&ftxt);
            if let Some((gi, g)) = groups_of(&out).iter().enumerate().find(|(_, g)| js::lower(&sval(jsv::get(g, "name"))) == gl) {
                at = fields_of(g).iter().position(|x| js::lower(&sval(jsv::get(x, "name"))) == fl).map(|fi| (gi, fi));
                if at.is_some() {
                    at = at.map(|(_, fi)| (gi, fi));
                }
            }
        }
        let Some((gi, fi)) = at else {
            errors.push(err("pi.err.csvrow", &[("group", jstr(&js::slice16(&gtxt, 40))), ("field", jstr(&js::slice16(&ftxt, 40)))]));
            continue;
        };
        let Some(J::Object(fm)) =
            out.get_mut("groups").and_then(|g| g.get_mut(gi)).and_then(|g| g.get_mut("fields")).and_then(|f| f.get_mut(fi))
        else {
            continue;
        };
        let kind = sval(fm.get("kind"));
        let fname_now = sval(fm.get("name"));
        match check_info_value(&kind, Some(&jstr(&value))) {
            Err(mut e) => {
                e.fill.insert("name".into(), jstr(&fname_now));
                errors.push(e);
            }
            Ok(c) => {
                let same = match (fm.get("value"), &c) {
                    (Some(J::Number(a)), J::Number(b)) => a.as_f64() == b.as_f64(),
                    (Some(a), b) => a == b,
                    (None, _) => false,
                };
                if !same {
                    fm.insert("value".into(), c);
                    changed += 1;
                }
            }
        }
    }
    (out, changed, errors)
}

/// The errors of a call as JSON (`[{ key, fill }]`).
pub fn errors_json(e: &[InfoErr]) -> J {
    errs_json(e)
}
